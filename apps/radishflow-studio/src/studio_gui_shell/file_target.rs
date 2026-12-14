use super::locale::tr;
use super::{ProjectOpenNotice, ProjectOpenNoticeLevel, ReadyAppState, paths_match};
use rf_store::FileOverwritePolicy;
use std::path::{Path, PathBuf};

pub(super) struct ExportTarget {
    pub(super) path: PathBuf,
    sha256: Option<String>,
}

impl ExportTarget {
    pub(super) fn requires_confirmation(&self) -> bool {
        self.sha256.is_some()
    }
}

impl ReadyAppState {
    pub(super) fn select_export_target(&mut self, path: PathBuf) -> Option<ExportTarget> {
        self.check_export_destination(&path)?;
        match save_target_fingerprint(&path) {
            Ok(sha256) => Some(ExportTarget { path, sha256 }),
            Err(error) => {
                self.project_open.notice = Some(ProjectOpenNotice {
                    level: ProjectOpenNoticeLevel::Error,
                    title: tr(
                        self.locale,
                        "无法检查导出目标",
                        "Cannot inspect export target",
                    )
                    .into(),
                    detail: error.to_string(),
                });
                None
            }
        }
    }

    pub(super) fn export_write_policy(
        &mut self,
        target: &ExportTarget,
    ) -> Option<FileOverwritePolicy> {
        self.check_export_destination(&target.path)?;
        let Some(expected) = target.sha256.as_deref() else {
            return Some(FileOverwritePolicy::Forbid);
        };
        let detail = match save_target_fingerprint(&target.path) {
            Ok(current) if current.as_deref() == Some(expected) => {
                return Some(FileOverwritePolicy::Allow);
            }
            Ok(_) => tr(
                self.locale,
                "目标文件已被改写或删除。",
                "The target file was changed or deleted.",
            )
            .into(),
            Err(error) => error.to_string(),
        };
        self.project_open.notice = Some(ProjectOpenNotice {
            level: ProjectOpenNoticeLevel::Warning,
            title: tr(
                self.locale,
                "导出覆盖确认已失效",
                "Export overwrite confirmation expired",
            )
            .into(),
            detail: format!(
                "{detail} {} ({})",
                tr(
                    self.locale,
                    "请重新选择导出目标。",
                    "Select the export target again."
                ),
                target.path.display()
            ),
        });
        None
    }

    fn check_export_destination(&mut self, path: &Path) -> Option<()> {
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let Some(project) = workspace.document_path.as_deref() else {
            return Some(());
        };
        let reason = if same_export_destination(path, project) {
            tr(
                self.locale,
                "此路径属于当前工程文件。",
                "This path belongs to the open project file.",
            )
        } else if same_export_destination(path, &rf_store::studio_layout_path_for_project(project))
        {
            tr(
                self.locale,
                "此路径用于保存当前工程的画布布局。",
                "This path is used for the open project's canvas layout.",
            )
        } else {
            return Some(());
        };
        let retry = tr(
            self.locale,
            "请选择其他导出文件名。",
            "Choose another export filename.",
        );
        self.project_open.notice = Some(ProjectOpenNotice {
            level: ProjectOpenNoticeLevel::Warning,
            title: tr(
                self.locale,
                "导出目标与工程文件冲突",
                "Export target conflicts with project files",
            )
            .into(),
            detail: format!("{reason} {retry} ({})", path.display()),
        });
        None
    }
}

fn same_export_destination(target: &Path, protected: &Path) -> bool {
    if paths_match(target, protected) {
        return true;
    }
    // Reserve the layout name before its first save, including case variants.
    // Existing, distinct files on a case-sensitive volume keep their identity.
    let same_name = target
        .file_name()
        .zip(protected.file_name())
        .is_some_and(|(left, right)| left.eq_ignore_ascii_case(right));
    same_name
        && !protected.exists()
        && paths_match(parent_directory(target), parent_directory(protected))
}

fn parent_directory(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

pub(super) fn save_target_fingerprint(path: &Path) -> rf_types::RfResult<Option<String>> {
    let inspect_error = |error: std::io::Error| {
        rf_types::RfError::invalid_input(format!("inspect save target {}: {error}", path.display()))
    };
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => std::fs::File::open(path)
            .and_then(rf_store::sha256_reader_hex)
            .map(Some)
            .map_err(inspect_error),
        Ok(_) => Err(rf_types::RfError::invalid_input(format!(
            "save target {} is not a regular file",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(inspect_error(error)),
    }
}
