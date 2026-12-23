use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResultExportFormat {
    SnapshotText,
    RecycleTableCsv,
}

impl ResultExportFormat {
    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::SnapshotText => "txt",
            Self::RecycleTableCsv => "csv",
        }
    }
}

pub(super) trait ProjectFilePicker {
    fn supports_equipment_export_dialogs(&self) -> bool {
        false
    }
    fn pick_equipment_export_file(
        &mut self,
        _format: super::equipment::CalculationTableFormat,
    ) -> Option<PathBuf> {
        None
    }
    fn supports_project_dialogs(&self) -> bool {
        true
    }
    fn pick_pr76_file(&mut self, _title: &str, _directory: &std::path::Path) -> Option<PathBuf> {
        None
    }
    fn supports_result_export_dialogs(&self) -> bool {
        true
    }
    fn pick_project_file(&mut self) -> Option<PathBuf>;
    fn pick_save_project_file(&mut self) -> Option<PathBuf>;
    fn pick_result_export_file(&mut self, format: ResultExportFormat) -> Option<PathBuf>;
}

#[derive(Debug, Default)]
pub(super) struct NativeProjectFilePicker {
    dialog_sequence: u64,
}

impl NativeProjectFilePicker {
    fn trace_selection(
        &mut self,
        operation: &str,
        select: impl FnOnce() -> Option<PathBuf>,
    ) -> Option<PathBuf> {
        if !cfg!(any(target_os = "windows", target_os = "macos")) {
            return select();
        }
        use std::io::Write;

        self.dialog_sequence += 1;
        let sequence = self.dialog_sequence;
        let process = std::process::id();
        let thread = std::thread::current().id();
        let started = std::time::Instant::now();
        // Diagnostic sequence only; never used as a document or request identity.
        // Release stderr before entering the modal loop. Logging failures must not
        // change picker behavior, and selected paths must not enter this trace.
        let _ = writeln!(
            std::io::stderr().lock(),
            "[radishflow-studio] native dialog started process={process} sequence={sequence} operation={operation} thread={thread:?}"
        );
        let selection = select();
        // rfd returns None for no selection; it does not expose a structured
        // failure reason, so do not claim that every None was a user cancellation.
        let outcome = if selection.is_some() {
            "selected"
        } else {
            "no_selection"
        };
        let _ = writeln!(
            std::io::stderr().lock(),
            "[radishflow-studio] native dialog returned process={process} sequence={sequence} operation={operation} outcome={outcome} elapsed_ms={}",
            started.elapsed().as_millis()
        );
        selection
    }
}

impl ProjectFilePicker for NativeProjectFilePicker {
    fn supports_equipment_export_dialogs(&self) -> bool {
        cfg!(any(target_os = "windows", target_os = "macos"))
    }
    fn pick_equipment_export_file(
        &mut self,
        format: super::equipment::CalculationTableFormat,
    ) -> Option<PathBuf> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let operation = match format {
                super::equipment::CalculationTableFormat::Csv => "equipment_export_csv",
                super::equipment::CalculationTableFormat::Json => "equipment_export_json",
            };
            self.trace_selection(operation, || {
                rfd::FileDialog::new()
                    .set_title("Export RadishFlow equipment calculation")
                    .add_filter("Calculation table", &[format.extension()])
                    .set_file_name(format!("equipment-calculation.{}", format.extension()))
                    .save_file()
            })
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = format;
            None
        }
    }
    fn supports_project_dialogs(&self) -> bool {
        cfg!(any(target_os = "windows", target_os = "macos"))
    }
    fn pick_project_file(&mut self) -> Option<PathBuf> {
        self.trace_selection("project_open", pick_native_project_file)
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn pick_pr76_file(&mut self, title: &str, directory: &std::path::Path) -> Option<PathBuf> {
        self.trace_selection("pr76_package", || {
            rfd::FileDialog::new()
                .set_title(title)
                .set_directory(directory)
                .add_filter("JSON", &["json"])
                .pick_file()
        })
    }

    fn pick_save_project_file(&mut self) -> Option<PathBuf> {
        self.trace_selection("project_save", pick_native_save_project_file)
    }

    fn supports_result_export_dialogs(&self) -> bool {
        cfg!(any(target_os = "windows", target_os = "macos"))
    }

    fn pick_result_export_file(&mut self, format: ResultExportFormat) -> Option<PathBuf> {
        let operation = match format {
            ResultExportFormat::SnapshotText => "result_export",
            ResultExportFormat::RecycleTableCsv => "recycle_table_csv",
        };
        self.trace_selection(operation, || pick_native_result_export_file(format))
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn pick_native_project_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Open RadishFlow project")
        .add_filter("RadishFlow project", &["rfproj.json"])
        .pick_file()
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn pick_native_save_project_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Save RadishFlow project")
        .add_filter("RadishFlow project", &["rfproj.json"])
        .save_file()
        .map(ensure_project_file_extension)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn pick_native_project_file() -> Option<PathBuf> {
    None
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn pick_native_save_project_file() -> Option<PathBuf> {
    None
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn pick_native_result_export_file(format: ResultExportFormat) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new();
    match format {
        ResultExportFormat::SnapshotText => dialog
            .set_title("Export RadishFlow solve snapshot")
            .add_filter("Text", &["txt"]),
        ResultExportFormat::RecycleTableCsv => dialog
            .set_title("Export sensible recycle engineering table")
            .set_file_name("sensible-recycle.csv")
            .add_filter("CSV", &["csv"]),
    }
    .save_file()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn pick_native_result_export_file(_: ResultExportFormat) -> Option<PathBuf> {
    None
}

#[cfg(any(test, target_os = "windows", target_os = "macos"))]
fn ensure_project_file_extension(path: PathBuf) -> PathBuf {
    let mut name = path.into_os_string();
    let suffix = rf_store::STORED_PROJECT_FILE_EXTENSION;
    if !name.as_encoded_bytes().ends_with(suffix.as_bytes()) {
        name.push(suffix);
    }
    name.into()
}

pub(super) fn ensure_result_extension(path: PathBuf, format: ResultExportFormat) -> PathBuf {
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(format.extension()))
    {
        return path;
    }
    let mut value = path.into_os_string();
    value.push(".");
    value.push(format.extension());
    PathBuf::from(value)
}

impl super::ReadyAppState {
    pub(super) fn project_dialogs_available(&mut self) -> bool {
        if self.project_file_picker.supports_project_dialogs() {
            return true;
        }
        self.project_open.notice = Some(super::ProjectOpenNotice {
            level: super::ProjectOpenNoticeLevel::Warning,
            title: "文件选择器不可用".to_string(),
            detail: "当前平台尚未接入原生项目文件选择器，工作区保持不变。".to_string(),
        });
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_extension_is_appended_once_with_the_existing_case_rule() {
        for (name, expected) in [
            ("进料 �", "进料 �.rfproj.json"),
            ("draft.rfproj.json", "draft.rfproj.json"),
            ("draft.RFPROJ.JSON", "draft.RFPROJ.JSON.rfproj.json"),
        ] {
            assert_eq!(
                ensure_project_file_extension(name.into()),
                PathBuf::from(expected)
            );
        }
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn project_extension_preserves_the_native_directory_and_file_name() {
        use std::ffi::OsString;
        #[cfg(unix)]
        let name = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(vec![0x80])
        };
        #[cfg(windows)]
        let name = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[0xd800])
        };
        let path = PathBuf::from(&name).join(&name);
        let mut expected = path.clone().into_os_string();
        expected.push(".rfproj.json");
        let target = ensure_project_file_extension(path);
        assert_eq!(target.as_os_str(), expected);
        assert_eq!(ensure_project_file_extension(target).as_os_str(), expected);
    }
}
