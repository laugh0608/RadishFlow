use super::{Locale, egui, h3, tr};
use crate::studio_gui_shell::ProjectFilePicker;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(in crate::studio_gui_shell) struct Selection {
    manifest: FileInput,
    payload: FileInput,
    pub(super) focus: bool,
}

#[derive(Default)]
struct FileInput {
    entry: String,
    // Keep native paths lossless until the user edits the displayed text.
    picked: Option<PathBuf>,
}

pub(in crate::studio_gui_shell) struct FileFields {
    pub(in crate::studio_gui_shell) changed: bool,
    pub(in crate::studio_gui_shell) first_missing: Option<egui::Response>,
}

impl FileInput {
    fn missing(&self) -> bool {
        self.entry.trim().is_empty()
    }

    fn resolve(&self, base: &Path) -> PathBuf {
        base.join(
            self.picked
                .as_deref()
                .unwrap_or_else(|| Path::new(&self.entry)),
        )
    }

    fn render(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        title: &str,
        base: &Path,
        picker: &mut dyn ProjectFilePicker,
        focus: bool,
    ) -> FileFields {
        ui.push_id(label, |ui| {
            ui.horizontal(|ui| {
                let name = ui.label(label);
                let mut changed = false;
                if picker.supports_project_dialogs()
                    && h3::button(ui, title).clicked()
                    && let Some(path) = picker.pick_pr76_file(title, base)
                {
                    self.entry = path.to_string_lossy().into_owned();
                    self.picked = Some(path);
                    changed = true;
                }
                let response = ui
                    .add(egui::TextEdit::singleline(&mut self.entry).desired_width(f32::INFINITY))
                    .labelled_by(name.id);
                if focus {
                    response.request_focus();
                    response.scroll_to_me(Some(egui::Align::Center));
                }
                h3::reveal_focus(&response);
                if response.changed() {
                    self.picked = None;
                    changed = true;
                }
                FileFields {
                    changed,
                    first_missing: self.missing().then_some(response),
                }
            })
            .inner
        })
        .inner
    }
}

impl Selection {
    pub(in crate::studio_gui_shell) fn complete(&self) -> bool {
        !self.manifest.missing() && !self.payload.missing()
    }

    pub(in crate::studio_gui_shell) fn paths(&self, project: &Path) -> (PathBuf, PathBuf) {
        let base = project.parent().unwrap_or(Path::new("."));
        (self.manifest.resolve(base), self.payload.resolve(base))
    }

    pub(in crate::studio_gui_shell) fn set_paths(&mut self, manifest: &Path, payload: &Path) {
        for (input, path) in [(&mut self.manifest, manifest), (&mut self.payload, payload)] {
            input.entry = path.to_string_lossy().into_owned();
            input.picked = Some(path.to_owned());
        }
    }

    pub(super) fn render(
        &mut self,
        ui: &mut egui::Ui,
        l: Locale,
        project: &Path,
        picker: &mut dyn ProjectFilePicker,
    ) -> bool {
        self.render_fields(
            ui,
            l,
            project,
            picker,
            tr(
                l,
                "相对路径从工程目录解析。更换文件会清除结果。",
                "Paths are relative to the project folder. Changing files clears results.",
            ),
        )
        .changed
    }

    pub(in crate::studio_gui_shell) fn render_fields(
        &mut self,
        ui: &mut egui::Ui,
        l: Locale,
        project: &Path,
        picker: &mut dyn ProjectFilePicker,
        hint: &str,
    ) -> FileFields {
        h3::panel(ui)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(tr(l, "本地物性包", "Local property package"));
                    ui.small(hint);
                });
                let base = project.parent().unwrap_or(Path::new("."));
                let manifest = self.manifest.render(
                    ui,
                    tr(l, "清单", "Manifest"),
                    tr(l, "选择清单", "Choose manifest"),
                    base,
                    picker,
                    std::mem::take(&mut self.focus),
                );
                let payload = self.payload.render(
                    ui,
                    tr(l, "数据", "Payload"),
                    tr(l, "选择数据", "Choose payload"),
                    base,
                    picker,
                    false,
                );
                FileFields {
                    changed: manifest.changed || payload.changed,
                    first_missing: manifest.first_missing.or(payload.first_missing),
                }
            })
            .inner
    }
}
