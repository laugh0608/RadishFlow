//! Edit the selected independent inlet without disturbing the saved rating during drafting.
use super::*;
use radishflow_studio::StudioH3Review;
use rf_model::equipment::ConcentricTubeRatingTask;
use rf_types::units::{DisplayUnitSet, QuantityKind};
use rf_ui::engineering::editor::QuantityDraft;

pub(super) struct ColdInletEditor {
    member: EquipmentCaseKey,
    flow: QuantityDraft,
    focus_input: bool,
    notice: Option<String>,
}

enum Action {
    Stay,
    Cancel,
    Save(f64),
}

impl ColdInletEditor {
    pub(super) fn new(task: &ConcentricTubeRatingTask, units: &DisplayUnitSet) -> Self {
        let quantity = QuantityKind::MolarFlow;
        let unit = units.unit_for(quantity);
        let flow = task.case.cold.inlet.molar_flow_mol_s.map_or_else(
            || QuantityDraft::empty(unit),
            |si| QuantityDraft::from_si(si, quantity, unit),
        );
        Self {
            member: h3::member(task),
            flow,
            focus_input: true,
            notice: None,
        }
    }

    fn render(
        &mut self,
        ctx: &egui::Context,
        l: StudioShellLocale,
        task: &ConcentricTubeRatingTask,
        path: &std::path::Path,
    ) -> Action {
        let mut action = Action::Stay;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(tr(l, "编辑冷侧入口流量", "Edit cold inlet flow"));
            ui.label(h3::case_title(task));
            ui.label(path.display().to_string());
            ui.label(tr(
                l,
                "应用后写回此工程，工况需重新校核。",
                "Applying saves this project and clears the previous rating.",
            ));
            let unit = self.flow.unit().definition().symbol;
            let label = ui.label(format!(
                "{} ({unit})",
                tr(l, "冷侧入口摩尔流量", "Cold inlet molar flow")
            ));
            let mut text = self.flow.text().to_owned();
            let input = ui.text_edit_singleline(&mut text).labelled_by(label.id);
            if std::mem::take(&mut self.focus_input) {
                input.request_focus();
            }
            if input.changed() {
                self.flow.set_text(text);
                self.notice = None;
            }
            let value = self
                .flow
                .value(QuantityKind::MolarFlow)
                .ok()
                .filter(|v| v.is_finite() && *v > 0.0);
            if value.is_none() {
                ui.label(tr(
                    l,
                    "请输入大于零的有效流量。",
                    "Enter a valid positive flow.",
                ));
            }
            if let Some(message) = &self.notice {
                ui.label(message);
            }
            ui.horizontal_wrapped(|ui| {
                if h3::button(ui, tr(l, "取消", "Cancel")).clicked() {
                    action = Action::Cancel;
                }
                let changed = value.is_some() && value != task.case.cold.inlet.molar_flow_mol_s;
                if ui
                    .add_enabled(
                        changed,
                        egui::Button::new(tr(l, "应用并保存", "Apply and save")),
                    )
                    .clicked()
                    && let Some(si) = value
                {
                    action = Action::Save(si);
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            Action::Cancel
        } else {
            action
        }
    }
}

fn independent_inputs(project: &StudioReadOnlyProject) -> Option<&StudioH3Review> {
    match project {
        StudioReadOnlyProject::H3(inputs) => Some(inputs),
        StudioReadOnlyProject::H3Flow(flow) => Some(flow.saved_inputs()),
        _ => None,
    }
}

impl ReadyAppState {
    pub(super) fn render_h3_inlet_editor(&mut self, ctx: &egui::Context) {
        let view = self.read_only_project.as_mut().expect("H3 review");
        let editor = view.inlet_editor.as_mut().expect("cold inlet editor");
        let inputs = independent_inputs(&view.project).expect("H3 inputs");
        let task = inputs
            .case(&editor.member)
            .expect("selected immutable case");
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            view.inlet_editor = None;
            return;
        }
        match editor.render(ctx, self.locale, task, &view.path) {
            Action::Stay => return,
            Action::Cancel => {
                view.inlet_editor = None;
                self.refresh_h3_review_on_return(false);
            }
            Action::Save(si) => {
                if self
                    .platform_host
                    .modeling_inputs()
                    .workspace
                    .document_path
                    .as_deref()
                    .is_some_and(|p| paths_match(p, &view.path))
                {
                    editor.notice = Some(
                        tr(
                            self.locale,
                            "当前工作区正在使用此文件。",
                            "The active workspace owns this file.",
                        )
                        .into(),
                    );
                    return;
                }
                if let Err(error) = inputs.save_independent_cold_flow(&editor.member, si) {
                    editor.notice = Some(error.to_string());
                    return;
                }
                let member = editor.member.clone();
                let path = view.path.clone();
                self.close_read_only_project();
                match read_studio_gui_project(&path) {
                    Ok(StudioProjectOpen::ReadOnly(project))
                        if independent_inputs(&project)
                            .and_then(|r| r.case(&member))
                            .is_some_and(|task| task.case.flow_association.is_none()) =>
                    {
                        let mut next = ReadOnlyProjectView::new(path, project);
                        next.independent_tab = true;
                        next.h3.select_saved_case(member);
                        self.read_only_project = Some(next);
                    }
                    result => {
                        self.project_open.notice = Some(ProjectOpenNotice {
                            level: ProjectOpenNoticeLevel::Error,
                            title: tr(
                                self.locale,
                                "已保存，无法重新打开工况",
                                "Saved, could not reopen the case",
                            )
                            .into(),
                            detail: result.err().map_or_else(
                                || path.display().to_string(),
                                |error| error.to_string(),
                            ),
                        });
                    }
                }
            }
        }
        ctx.request_repaint();
    }
}
