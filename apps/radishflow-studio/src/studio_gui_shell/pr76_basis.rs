//! Local PR76 selection belongs to this editor instance. Neither paths nor the
//! identity used to approve a particular package are part of the v4 document.
use super::*;
use locale::tr;
use project_read_only::pr76::files::Selection;
use radishflow_studio::pr76_edit_session::binding::{
    Binding, Files, Identity, LoadFailure, Package,
};
use rf_property_package::PackageFailureKind;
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
struct Record {
    document_id: String,
    project_sha256: String,
    files: Files,
    identity: Identity,
}

pub(super) fn load_failure_message(error: LoadFailure, locale: StudioShellLocale) -> String {
    let error = match error {
        LoadFailure::RelativePath => {
            return concat!(
                "未命名工程请选择文件或输入绝对路径。",
                "Use absolute paths before saving a project."
            )
            .into();
        }
        LoadFailure::Changed => {
            return format!(
                "{} · 物性包已变更，请重新确认。Package changed. Confirm it again.",
                PackageFailureKind::MetadataMismatch.diagnostic_code()
            );
        }
        LoadFailure::MissingEnthalpy => {
            return concat!(
                "property_package.pr76.missing_enthalpy_model · ",
                "该包缺少 PR76 流程所需的焓模型。Missing enthalpy model."
            )
            .into();
        }
        LoadFailure::MissingFile(reason) | LoadFailure::Invalid(reason) => return reason,
        LoadFailure::Package(error) => error,
    };
    let context = error.source.context();
    let kind = error.kind.diagnostic_code();
    // Preserve the loader's diagnostic as well as its source. Only typed
    // references can identify a pair. Never infer IDs from error prose.
    let Some(code) = context.diagnostic_code().filter(|code| *code != kind) else {
        return format!("{kind} · {}", error.source);
    };
    let detail = format!("{kind} · {code} · {}", error.source);
    if code == "thermo.pr76.missing_binary_parameter"
        && let [a, b] = context.related_component_ids()
    {
        let title = tr(
            locale,
            "缺少二元交互参数",
            "Missing binary interaction parameter",
        );
        let hint = tr(
            locale,
            "请核对物性包。缺失记录不能当作显式零值。",
            "Check the package. A missing record cannot be treated as an explicit zero.",
        );
        return format!("{title} · {a} / {b}\n{hint}\n{detail}");
    }
    detail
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
    worker: JoinHandle<Result<Package, LoadFailure>>,
}

#[derive(Default)]
pub(super) struct Basis {
    saved: Option<SavedProject>,
    inputs: Selection,
    previous: Option<Identity>,
    active: Option<Binding>,
    applied: bool,
    binding_failure: Option<String>,
    candidate: Option<Package>,
    selected: BTreeSet<ComponentId>,
    pending: Option<Pending>,
    focused: Option<bool>,
    recheck: bool,
    notice: Option<String>,
    cache_error: Option<String>,
}

impl Basis {
    pub(super) fn binding(&self) -> Option<Binding> {
        self.active.clone()
    }

    pub(super) fn applied(&self) -> bool {
        self.applied
    }

    pub(super) fn validating(&self) -> bool {
        self.pending.as_ref().is_some_and(|job| {
            !matches!(job.purpose, Purpose::Preview)
                || self
                    .active
                    .as_ref()
                    .is_some_and(|p| p.package().files() == &job.files)
        })
    }

    pub(super) fn binding_failure(&self) -> Option<&str> {
        self.binding_failure.as_deref()
    }

    fn discard_candidate_for(&mut self, files: &Files) {
        if self
            .candidate
            .as_ref()
            .is_some_and(|candidate| candidate.files() == files)
        {
            self.candidate = None;
            self.selected.clear();
        }
    }

    pub(super) fn reject_binding(&mut self, reason: String) {
        // A run can revoke a binding while Edit components is still open.
        // Only the candidate based on those files lost its validation.
        if let Some(binding) = self.binding() {
            self.discard_candidate_for(binding.package().files());
        }
        self.invalidate();
        self.binding_failure = Some(reason.clone());
        self.notice = Some(reason);
    }

    fn confirm(&mut self, package: Package) {
        self.previous = None;
        self.binding_failure = None;
        if self.active.as_ref().is_none_or(|active| {
            active.package().files() != package.files()
                || active.package().identity() != package.identity()
        }) {
            self.active = Some(package.bind());
        }
    }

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
            self.previous = Some(old.package().identity().clone());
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
                if matches!(purpose, Purpose::Restore(_))
                    || self
                        .active
                        .as_ref()
                        .is_some_and(|p| p.package().files() == &files)
                {
                    self.reject_binding(error.to_string());
                } else {
                    self.notice = Some(error.to_string());
                }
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
            let files = package.files().clone();
            let checkpoint = self.project_departure_checkpoint();
            self.pr76_basis
                .start(files, Purpose::Apply(Box::new(checkpoint)));
        }
    }

    fn check_active_pr76(&mut self) {
        if let Some(binding) = &self.pr76_basis.active {
            self.pr76_basis
                .start(binding.package().files().clone(), Purpose::Recheck);
        }
    }

    pub(super) fn check_pr76_declaration(&mut self) {
        let Some(active) = &self.pr76_basis.active else {
            return;
        };
        if active.expired() {
            self.pr76_basis.reject_binding(format!(
                "{} · {}",
                PackageFailureKind::Expired.diagnostic_code(),
                tr(
                    self.locale,
                    "物性包已到期，请重新确认。",
                    "Package expired. Confirm it again."
                )
            ));
        } else if !active.matches_flow(&self.platform_host.document().flowsheet) {
            self.pr76_basis.invalidate();
            self.pr76_basis.notice = Some(
                tr(
                    self.locale,
                    "工程声明已变，请重新确认物性包。",
                    "Project basis changed. Confirm the package again.",
                )
                .into(),
            );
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
        self.check_pr76_declaration();
        if self
            .pr76_basis
            .pending
            .as_ref()
            .is_some_and(|job| job.worker.is_finished())
        {
            let job = self.pr76_basis.pending.take().expect("finished job");
            let result = job.worker.join().unwrap_or_else(|_| {
                Err(LoadFailure::Invalid(
                    "PR76 package validation worker failed".into(),
                ))
            });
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
            .and_then(|p| p.package().identity().expires_at())
            && let Ok(delay) = until.duration_since(SystemTime::now())
        {
            ctx.request_repaint_after(delay.min(Duration::from_secs(3600)));
        }
    }
}
