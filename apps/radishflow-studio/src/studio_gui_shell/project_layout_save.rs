use super::*;

#[derive(Default)]
pub(super) struct ManualCanvasViewport {
    offset: Option<rf_ui::CanvasPoint>,
    needs_write: bool,
    // A position-only write can fail even when the viewport is up to date.
    retry_layout_for: Option<PathBuf>,
}

impl ManualCanvasViewport {
    pub(super) fn load(path: Option<&std::path::Path>) -> RfResult<Self> {
        let offset = match path {
            Some(path) => load_persisted_canvas_viewport(path)?,
            None => None,
        };
        Ok(Self {
            offset,
            ..Self::default()
        })
    }

    pub(super) fn initial_fit(&self) -> CanvasInitialViewportFitState {
        self.offset
            .map(|p| CanvasInitialViewportFitState::restore(egui::vec2(p.x as f32, p.y as f32)))
            .unwrap_or_default()
    }
}

pub(super) enum CanvasViewportSave {
    Saved,
    SessionOnly,
    Failed(String),
}

impl ReadyAppState {
    pub(super) fn layout_retry_pending(&self) -> bool {
        self.current_project_path().is_some_and(|path| {
            self.manual_canvas_viewport.retry_layout_for.as_deref() == Some(path)
        })
    }

    pub(super) fn retry_canvas_layout(&mut self) -> bool {
        self.persist_saved_canvas_layout(false);
        if self.layout_retry_pending() {
            return false;
        }
        self.project_open.notice = Some(ProjectOpenNotice {
            level: ProjectOpenNoticeLevel::Info,
            title: locale::tr(self.locale, "画布布局已保存", "Canvas layout saved").into(),
            detail: locale::tr(
                self.locale,
                "本次仅保存了画布布局，工程正文未改写。",
                "Only the canvas layout was saved. The project file was left unchanged.",
            )
            .into(),
        });
        true
    }

    pub(super) fn update_canvas_viewport_offset(
        &mut self,
        offset: egui::Vec2,
    ) -> CanvasViewportSave {
        self.canvas_initial_viewport_fit.set_offset(offset);
        let point = rf_ui::CanvasPoint::new(offset.x as f64, offset.y as f64);
        self.manual_canvas_viewport.offset = Some(point);
        self.manual_canvas_viewport.needs_write = true;
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let Some(project_path) = workspace.document_path.as_deref() else {
            return CanvasViewportSave::SessionOnly;
        };
        match save_persisted_canvas_viewport(project_path, point) {
            Ok(()) => {
                self.manual_canvas_viewport.needs_write = false;
                CanvasViewportSave::Saved
            }
            Err(error) => CanvasViewportSave::Failed(format!(
                "[{}] {} ({})",
                error.code().as_str(),
                error.message(),
                rf_store::studio_layout_path_for_project(project_path).display()
            )),
        }
    }

    pub(super) fn persist_saved_canvas_layout(&mut self, save_as: bool) {
        let window = self.platform_host.snapshot().window_model();
        let Some(path) = self
            .platform_host
            .modeling_inputs()
            .workspace
            .document_path
            .as_deref()
        else {
            return;
        };
        let positions = window
            .canvas
            .widget
            .view()
            .unit_blocks
            .iter()
            .filter_map(|unit| {
                unit.layout_position
                    .map(|position| (rf_types::UnitId::new(&unit.unit_id), position))
            })
            .collect();
        let write = if save_as || self.manual_canvas_viewport.needs_write {
            let write = radishflow_studio::save_persisted_canvas_layout(
                path,
                &positions,
                self.manual_canvas_viewport.offset,
            );
            self.manual_canvas_viewport.needs_write = write.is_err();
            write
        } else {
            radishflow_studio::save_persisted_canvas_unit_positions(path, &positions)
        };
        let closing = self
            .project_open
            .pending_close_window_confirmation
            .is_some();
        self.manual_canvas_viewport.retry_layout_for =
            (write.is_err() && (closing || self.is_pr76_authoring())).then(|| path.to_owned());
        if let Err(error) = write {
            let layout = rf_store::studio_layout_path_for_project(path);
            let detail = locale::tr(
                self.locale,
                "工程数据已保存。布局写入失败，请检查以下布局文件后重试保存。",
                "Project data was saved. The layout write failed. Check the layout file below and retry saving.",
            );
            self.project_open.notice = Some(ProjectOpenNotice {
                level: ProjectOpenNoticeLevel::Warning,
                title: locale::tr(
                    self.locale,
                    "项目已保存，布局保存失败",
                    "Project saved, layout save failed",
                )
                .into(),
                detail: format!(
                    "{detail}\n{}\n[{}] {}",
                    layout.display(),
                    error.code().as_str(),
                    error.message()
                ),
            });
        }
        if closing {
            // A successful project write advanced the baseline even if its layout failed.
            self.remember_project_departure();
        }
    }
}
