//! Local PR76 selection belongs to this editor instance. Neither paths nor the
//! identity used to approve a particular package are part of the v4 document.
use super::*;
use locale::tr;
use project_read_only::pr76::files::Selection;
use rf_property_package::Pr76PropertyPackageDescriptor;
use rf_types::ComponentId;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path, thread::JoinHandle};

mod cache;
mod components;
mod lifecycle;
mod panel;
#[cfg(test)]
mod tests;
use cache::Cache;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Files {
    manifest: PathBuf,
    payload: PathBuf,
}

// Source, classification and no-lease policy are invariant in this loader.
// Compare canonical verified content rather than raw JSON formatting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    package_id: String,
    version: String,
    expires_at: Option<SystemTime>,
    components: Vec<String>,
    manifest_schema: u32,
    payload_schema: u32,
    fingerprint: String,
    bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    document_id: String,
    project_sha256: String,
    files: Files,
    identity: Identity,
}

#[derive(Debug, Clone)]
struct Package {
    files: Files,
    identity: Identity,
    descriptor: Pr76PropertyPackageDescriptor,
}

impl Files {
    fn validate_paths(&self) -> Result<(), String> {
        if !self.manifest.is_absolute() || !self.payload.is_absolute() {
            return Err(
                "未命名工程请选择文件或输入绝对路径。Use absolute paths before saving a project."
                    .into(),
            );
        }
        Ok(())
    }

    fn load(self) -> Result<Package, String> {
        self.validate_paths()?;
        let loaded =
            radishflow_studio::pr76_review::load_local_pr76_package(&self.manifest, &self.payload)
                .map_err(|e| format!("{} · {}", e.kind.diagnostic_code(), e.source))?;
        if loaded.enthalpy_model().is_none() {
            return Err("property_package.pr76.missing_enthalpy_model · 该包缺少 PR76 流程所需的焓模型。Missing enthalpy model.".into());
        }
        let manifest = loaded.manifest();
        let provenance = loaded.provenance();
        let identity = Identity {
            package_id: manifest.package_id.clone(),
            version: manifest.version.clone(),
            expires_at: manifest.expires_at,
            components: manifest
                .component_ids
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            manifest_schema: provenance.manifest_schema_version,
            payload_schema: provenance.payload_schema_version,
            fingerprint: provenance.payload_fingerprint.clone(),
            bytes: provenance.canonical_payload_size_bytes,
        };
        Ok(Package {
            files: self,
            identity,
            descriptor: loaded.descriptor().clone(),
        })
    }
}

impl Package {
    fn expired(&self) -> bool {
        self.identity
            .expires_at
            .is_some_and(|until| SystemTime::now() >= until)
    }

    fn matches_document(&self, app: &ReadyAppState) -> bool {
        let flow = &app.platform_host.document().flowsheet;
        flow.property_package_id() == Some(self.identity.package_id.as_str())
            && flow
                .components
                .keys()
                .all(|id| self.descriptor.components.iter().any(|c| &c.id == id))
    }
}

#[derive(Clone, Debug)]
struct SavedProject {
    path: PathBuf,
    sha256: String,
}

enum Purpose {
    Restore(Identity),
    Preview,
    Recheck,
    Apply(Box<rf_ui::ProjectDepartureCheckpoint>),
}

struct Pending {
    purpose: Purpose,
    files: Files,
    worker: JoinHandle<Result<Package, String>>,
}

#[derive(Default)]
pub(super) struct Basis {
    saved: Option<SavedProject>,
    inputs: Selection,
    previous: Option<Identity>,
    active: Option<Package>,
    candidate: Option<Package>,
    selected: BTreeSet<ComponentId>,
    pending: Option<Pending>,
    focused: Option<bool>,
    recheck: bool,
    notice: Option<String>,
    cache_error: Option<String>,
}

impl Basis {
    pub(super) fn status(&self, l: StudioShellLocale) -> &'static str {
        if self.pending.is_some() {
            tr(l, "正在校验物性包…", "Validating package…")
        } else if self.active.is_some() {
            tr(l, "已绑定物性包", "Package bound")
        } else {
            tr(l, "待确认物性包", "Package confirmation required")
        }
    }

    fn invalidate(&mut self) {
        if let Some(old) = self.active.take() {
            self.previous = Some(old.identity);
        }
    }

    fn edit_paths(&mut self) {
        self.pending = None;
        self.candidate = None;
        self.notice = None;
    }

    fn start(&mut self, files: Files, purpose: Purpose) {
        let paths = files.clone();
        self.notice = None;
        self.pending = None;
        match std::thread::Builder::new()
            .name("pr76-package".into())
            .spawn(move || paths.load())
        {
            Ok(worker) => {
                self.pending = Some(Pending {
                    purpose,
                    files,
                    worker,
                })
            }
            Err(error) => {
                if self.active.as_ref().is_some_and(|p| p.files == files) {
                    self.invalidate();
                }
                self.notice = Some(error.to_string());
            }
        }
    }
}

impl ReadyAppState {
    fn preview_pr76(&mut self) {
        let project = self
            .pr76_basis
            .saved
            .as_ref()
            .map(|s| s.path.as_path())
            .unwrap_or(Path::new(""));
        let (manifest, payload) = self.pr76_basis.inputs.paths(project);
        self.pr76_basis.candidate = None;
        self.pr76_basis
            .start(Files { manifest, payload }, Purpose::Preview);
    }

    fn apply_pr76(&mut self) {
        if let Some(package) = &self.pr76_basis.candidate {
            let files = package.files.clone();
            let checkpoint = self.project_departure_checkpoint();
            self.pr76_basis
                .start(files, Purpose::Apply(Box::new(checkpoint)));
        }
    }

    fn check_active_pr76(&mut self) {
        if let Some(package) = &self.pr76_basis.active {
            self.pr76_basis
                .start(package.files.clone(), Purpose::Recheck);
        }
    }

    // A worker has no access to the editor, the cache or its controls. Replacing
    // this host or editing paths drops the only handle allowed to publish.
    pub(super) fn poll_pr76_basis(&mut self, ctx: &egui::Context) {
        if !self.is_pr76_authoring() {
            return;
        }
        let focused = ctx.input(|input| input.focused);
        let changed = self.pr76_basis.focused.replace(focused);
        if focused && changed == Some(false) && self.pr76_basis.active.is_some() {
            self.pr76_basis.recheck = true;
        }
        if let Some(active) = &self.pr76_basis.active
            && (active.expired() || !active.matches_document(self))
        {
            self.pr76_basis.invalidate();
            self.pr76_basis.notice = Some(
                tr(
                    self.locale,
                    "物性包已到期或工程声明已变，请重新确认。",
                    "Package expired or project basis changed. Confirm again.",
                )
                .into(),
            );
        }
        if self
            .pr76_basis
            .pending
            .as_ref()
            .is_some_and(|job| job.worker.is_finished())
        {
            let job = self.pr76_basis.pending.take().expect("finished job");
            let result = job
                .worker
                .join()
                .unwrap_or_else(|_| Err("PR76 package validation worker failed".into()));
            self.finish_pr76(job.purpose, job.files, result);
        }
        if self.pr76_basis.pending.is_none() && std::mem::take(&mut self.pr76_basis.recheck) {
            self.check_active_pr76();
        }
        if self.pr76_basis.pending.is_some() {
            ctx.request_repaint_after(Duration::from_millis(20));
        }
        if let Some(until) = self
            .pr76_basis
            .active
            .as_ref()
            .and_then(|p| p.identity.expires_at)
            && let Ok(delay) = until.duration_since(SystemTime::now())
        {
            ctx.request_repaint_after(delay.min(Duration::from_secs(3600)));
        }
    }
}
