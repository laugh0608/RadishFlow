use super::*;

fn identity(ui: &mut egui::Ui, l: StudioShellLocale, title: &str, value: &Identity) {
    ui.group(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong(title);
            ui.label(format!("{} · {}", value.package_id(), value.version()));
            ui.small(format!("{} B", value.bytes()));
        });
        ui.add(
            egui::Label::new(egui::RichText::new(value.fingerprint()).monospace().small())
                .wrap()
                .selectable(true),
        );
        if let Some(expiry) = value.expires_at() {
            ui.small(format!(
                "{} {}",
                tr(l, "到期时间", "Expires"),
                utils::format_system_time(expiry)
            ));
        }
    });
}

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn render_pr76_basis(&mut self, ui: &mut egui::Ui) {
        let l = self.locale;
        ui.horizontal_wrapped(|ui| {
            ui.heading(tr(l, "物性与组分 · PR76", "Property basis · PR76"));
            ui.strong(self.pr76_basis.status(l));
            if ui
                .button(tr(l, "返回流程图", "Back to flowsheet"))
                .clicked()
            {
                self.enter_flowsheet_modeling_from_property();
            }
        });
        let flow = &self.platform_host.document().flowsheet;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(l, "工程声明", "Project package"));
            ui.strong(
                flow.property_package_id()
                    .unwrap_or(tr(l, "尚未指定", "Not assigned")),
            );
            ui.separator();
            ui.label(format!(
                "{} {}",
                tr(l, "工程组分", "Components"),
                flow.components.len()
            ));
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("pr76-property-basis")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.render_pr76_files(ui);
                self.render_pr76_summary(ui);
                ui.separator();
                ui.small(tr(
                    l,
                    "校验文件不会启动计算。确认并应用后，请回到流程图查看缺项、计算状态与结果。",
                    "Validating files does not start a run. After applying, return to the flowsheet for missing inputs, run status and results.",
                ));
            });
    }

    fn render_pr76_files(&mut self, ui: &mut egui::Ui) {
        let l = self.locale;
        let busy = self.pr76_basis.pending.is_some();
        let hint = if self.pr76_basis.saved.is_some() {
            tr(
                l,
                "相对路径从工程目录解析。只在本机记住已确认的文件。",
                "Relative to the project folder. Confirmed paths stay on this computer.",
            )
        } else {
            tr(
                l,
                "请选择文件或输入绝对路径。首次保存前只在本次会话内记忆。",
                "Choose files or enter absolute paths. Save the project to remember them locally.",
            )
        };
        ui.add_enabled_ui(!busy, |ui| {
            let project = self
                .pr76_basis
                .saved
                .as_ref()
                .map(|p| p.path.as_path())
                .unwrap_or(Path::new(""));
            let fields = self.pr76_basis.inputs.render_fields(
                ui,
                l,
                project,
                &mut *self.project_file_picker,
                hint,
            );
            if fields.changed {
                self.pr76_basis.edit_paths();
            }
            ui.horizontal_wrapped(|ui| {
                self.render_pr76_file_actions(ui, fields.first_missing.as_ref())
            });
        });
        if self.pr76_basis.pending.is_some() {
            ui.spinner();
            ui.ctx().request_repaint_after(Duration::from_millis(20));
        }
        let failure = self.pr76_basis.binding_failure();
        if let Some(reason) = failure {
            ui.colored_label(ui.visuals().error_fg_color, reason);
            if !busy {
                let guidance = if self.pr76_basis.candidate.is_some() {
                    tr(
                        l,
                        "候选包已通过校验。核对指纹和组分，确认并应用后仍需手动恢复计算。",
                        "Candidate validated. Check the fingerprint and components, confirm and apply, then resume manually.",
                    )
                } else {
                    tr(
                        l,
                        "修复或重新选择本地文件，再点「校验物性包」。确认后需手动恢复计算。",
                        "Repair or reselect the local files, then validate and confirm the package. Resume runs manually.",
                    )
                };
                ui.label(guidance);
            }
        }
        if self.pr76_awaits_resume() && !busy && self.pr76_basis.candidate.is_none() {
            ui.label(tr(
                l,
                "计算已暂停。点「恢复自动」按最新已应用的输入计算。",
                "Runs paused. Select Resume automatic runs to calculate with the latest applied inputs.",
            ));
        }
        if let Some(text) = self.pr76_basis.notice.as_deref()
            && Some(text) != failure
        {
            ui.add(egui::Label::new(text).wrap());
        }
        self.render_pr76_property_failure(ui);
        if let Some(error) = &self.pr76_basis.cache_error {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "{} {error}",
                    tr(l, "本机记录不可用。", "Local record unavailable.")
                ),
            );
            if !busy
                && self.pr76_basis.active.is_some()
                && ui.button(tr(l, "重试记忆", "Retry local save")).clicked()
            {
                self.remember_pr76();
            }
        }
    }

    fn render_pr76_file_actions(
        &mut self,
        ui: &mut egui::Ui,
        first_missing: Option<&egui::Response>,
    ) {
        let l = self.locale;
        let validate = ui.add_enabled(
            first_missing.is_none(),
            egui::Button::new(tr(l, "校验物性包", "Validate package")),
        );
        if self.pr76_basis.pending.is_none() {
            self.focus_specification_section(
                first_missing.unwrap_or(&validate),
                radishflow_studio::modeling_specifications::SpecificationTarget::ProjectComponents,
            );
        }
        if validate.clicked() {
            self.preview_pr76();
        }
        if self.pr76_basis.active.is_some()
            && ui.button(tr(l, "重新核对", "Recheck files")).clicked()
        {
            self.check_active_pr76();
        }
        if self.pr76_basis.active.is_some()
            && self.pr76_basis.candidate.is_none()
            && ui.button(tr(l, "编辑组分", "Edit components")).clicked()
            && let Some(active) = &self.pr76_basis.active
        {
            let files = active.package().files().clone();
            self.pr76_basis
                .inputs
                .set_paths(&files.manifest, &files.payload);
            self.preview_pr76();
        }
        if (self.pr76_basis.saved.is_some() || self.pr76_basis.active.is_some())
            && ui
                .button(tr(l, "忘记本机绑定", "Forget local binding"))
                .clicked()
        {
            self.forget_pr76();
        }
    }

    fn render_pr76_summary(&mut self, ui: &mut egui::Ui) {
        let l = self.locale;
        ui.add_space(5.0);
        if let Some(active) = &self.pr76_basis.active {
            identity(
                ui,
                l,
                tr(l, "已确认", "Confirmed"),
                active.package().identity(),
            );
            ui.collapsing(
                tr(l, "已确认的文件路径", "Confirmed file paths"),
                |ui| {
                    ui.label(active.package().files().manifest.display().to_string());
                    ui.label(active.package().files().payload.display().to_string());
                },
            );
        } else if let Some(old) = &self.pr76_basis.previous {
            identity(ui, l, tr(l, "上次确认", "Last confirmed"), old);
        } else if self.pr76_basis.candidate.is_some() {
            ui.small(tr(
                l,
                "旧指纹未知，请核实本次文件来源。",
                "Previous fingerprint unknown. Verify the selected files.",
            ));
        }
        if self.pr76_basis.candidate.is_some() {
            ui.add_enabled_ui(self.pr76_basis.pending.is_none(), |ui| {
                self.render_pr76_selection(ui)
            });
        } else {
            let flow = &self.platform_host.document().flowsheet;
            for component in flow.components.values() {
                ui.label(format!("{} · {}", component.id.as_str(), component.name));
            }
            if flow.components.is_empty() {
                ui.small(tr(
                    l,
                    "尚未配置组分，可先搭图并保存。",
                    "No components configured. You can still build and save the flowsheet.",
                ));
            }
        }
    }

    fn render_pr76_selection(&mut self, ui: &mut egui::Ui) {
        let l = self.locale;
        let basis = &mut self.pr76_basis;
        let Some(package) = &basis.candidate else {
            return;
        };
        identity(ui, l, tr(l, "候选包", "Candidate"), package.identity());
        let flow = &self.platform_host.document().flowsheet;
        if flow
            .property_package_id()
            .is_some_and(|id| id != package.identity().package_id())
        {
            ui.colored_label(ui.visuals().warn_fg_color,tr(l,"换包将修改工程声明。请检查组分和流股。","Applying a different package changes the project. Check components and streams."));
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr(l, "按 ID 选择工程组分", "Select components by ID"));
            if ui.button(tr(l, "全选组分", "Select all")).clicked() {
                basis
                    .selected
                    .extend(package.descriptor().components.iter().map(|c| c.id.clone()));
            }
        });
        let available = &package.descriptor().components;
        let mut row = |id: &ComponentId, name: &str| {
            let mut selected = basis.selected.contains(id);
            if ui
                .checkbox(&mut selected, format!("{} · {name}", id.as_str()))
                .changed()
            {
                if selected {
                    basis.selected.insert(id.clone());
                } else {
                    basis.selected.remove(id);
                }
            }
        };
        for c in available {
            row(&c.id, &c.name);
        }
        for id in flow
            .components
            .keys()
            .filter(|id| !available.iter().any(|c| &c.id == *id))
        {
            row(id, tr(l, "候选包缺少此组分", "Missing from candidate"));
        }
        let candidate = self
            .pr76_basis
            .candidate
            .as_ref()
            .expect("selection is open");
        let check = components::check(self, candidate.descriptor(), &self.pr76_basis.selected);
        if let Err(e) = &check {
            ui.colored_label(ui.visuals().error_fg_color, e.to_string());
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    check.is_ok(),
                    egui::Button::new(tr(l, "确认并应用", "Confirm and apply")),
                )
                .clicked()
            {
                self.apply_pr76();
                ui.ctx().request_repaint();
            }
            if ui.button(tr(l, "取消选择", "Cancel selection")).clicked() {
                self.pr76_basis.edit_paths();
                if let Some(active) = &self.pr76_basis.active {
                    self.pr76_basis.inputs.set_paths(
                        &active.package().files().manifest,
                        &active.package().files().payload,
                    );
                    self.check_active_pr76();
                }
            }
        });
    }
}
