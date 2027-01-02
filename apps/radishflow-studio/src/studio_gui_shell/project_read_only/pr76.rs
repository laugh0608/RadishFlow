//! PR76 review owns its immutable snapshot. Only the worker handle outlives the
//! page, so closing the review revokes publication without blocking the UI.
use super::{ReadyAppState, StudioReadOnlyProject, StudioShellLocale, h3, tr};
use eframe::egui;
use radishflow_studio::{
    WorkspaceSolveProgress,
    pr76_review::{Pr76ReviewCompletion, Pr76ReviewJob, Pr76ReviewSession, Pr76RunFailure},
};
use rf_app::{FlowRunDisposition, FlowRunId};
use rf_property_package::PackageLoadError;
use rf_solver::pr76_execution::Pr76FlowPlan;
use rf_types::StreamId;
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
};

pub(in crate::studio_gui_shell) mod diagnostics;
pub(in crate::studio_gui_shell) mod files;
pub(in crate::studio_gui_shell) mod results;
#[cfg(test)]
mod tests;

type Locale = StudioShellLocale;

pub(in crate::studio_gui_shell) struct Worker {
    id: FlowRunId,
    progress: Arc<Mutex<Option<WorkspaceSolveProgress>>>,
    handle: JoinHandle<Pr76ReviewCompletion>,
}

impl Worker {
    fn spawn(job: Pr76ReviewJob) -> std::io::Result<Self> {
        let id = job.run_id().clone();
        // A bounded latest-value slot avoids queuing every recycle checkpoint.
        let progress = Arc::new(Mutex::new(None));
        let latest = progress.clone();
        let handle = thread::Builder::new()
            .name("pr76-review".into())
            .spawn(move || {
                job.execute(|p| *latest.lock().expect("PR76 progress slot poisoned") = Some(p))
            })?;
        Ok(Self {
            id,
            progress,
            handle,
        })
    }
}

pub(super) struct Review {
    session: Pr76ReviewSession,
    files: files::Selection,
    page: egui::Id,
    original: bool,
    selected: Option<StreamId>,
    notice: Option<Notice>,
}

enum Notice {
    Cancelled,
    Package(PackageLoadError),
    Worker(String),
}

#[derive(Default)]
enum Action {
    #[default]
    None,
    Close,
    Cancel,
    Run,
}

fn pressed(ctx: &egui::Context, target: egui::Key) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|event| {
            matches!(event,
                egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                if *key == target && modifiers.is_none()
            )
        })
    })
}

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn has_pr76_review(&self) -> bool {
        self.read_only_project
            .as_ref()
            .is_some_and(|view| view.pr76.is_some())
    }

    pub(super) fn render_pr76_review(&mut self, ctx: &egui::Context) {
        let busy = self.background_busy();
        let view = self.read_only_project.as_mut().expect("read-only project");
        let review = view.pr76.as_mut().expect("PR76 review");
        let l = self.locale;
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let escape = pressed(ctx, egui::Key::Escape);
        let mut action = Action::None;
        if close_requested {
            action = Action::Close;
        } else if escape && review.session.pending().is_some() {
            action = Action::Cancel;
        } else if escape && review.original {
            review.original = false;
            ctx.request_repaint();
        } else if escape {
            action = Action::Close;
        } else {
            if ctx.input(|i| i.events.contains(&egui::Event::WindowFocused(true))) {
                review.recheck();
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.push_id(review.page, |ui| {
                    action = review.toolbar(ui, l, busy, self.pr76_run.as_ref());
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt(review.original)
                        .show(ui, |ui| {
                            if review.original {
                                ui.label(view.path.display().to_string());
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(view.project.original_json())
                                            .monospace(),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                                return;
                            }
                            review.summary(ui, l, &view.path);
                            if review.files.render(
                                ui,
                                l,
                                &view.path,
                                self.project_file_picker.as_mut(),
                            ) {
                                // Even an incomplete or invalid replacement makes the old result stale.
                                review.session.clear_package();
                                review.notice = None;
                                review.selected = None;
                            }
                            review.content(ui, l, self.pr76_run.as_ref());
                        });
                });
            });
        }

        match action {
            Action::Close => {
                self.close_read_only_project();
                ctx.request_repaint();
            }
            Action::Cancel => {
                if let Some(worker) = self.pr76_run.as_ref()
                    && review.session.cancel(&worker.id)
                {
                    review.notice = Some(Notice::Cancelled);
                }
                ctx.request_repaint();
            }
            Action::Run if !busy && review.files.complete() => {
                self.pr76_run = review.start(&view.path);
                ctx.request_repaint();
                return;
            }
            _ => {}
        }
        // A click on Cancel must win even if the worker finished before this frame.
        self.poll_pr76_run(ctx);
    }

    pub(in crate::studio_gui_shell) fn poll_pr76_run(&mut self, ctx: &egui::Context) {
        if !self
            .pr76_run
            .as_ref()
            .is_some_and(|worker| worker.handle.is_finished())
        {
            return;
        }
        let worker = self.pr76_run.take().expect("finished worker");
        let reply = worker.handle.join();
        ctx.request_repaint();
        let Some(review) = self
            .read_only_project
            .as_mut()
            .and_then(|v| v.pr76.as_mut())
            .filter(|r| r.session.pending() == Some(&worker.id))
        else {
            // A detached, rebound or cancelled run cannot publish into any review.
            if reply.is_err() {
                eprintln!("[radishflow-studio] detached PR76 worker panicked");
            }
            return;
        };
        match reply {
            Ok(completion) => match review.session.accept(completion) {
                Ok(FlowRunDisposition::Applied) => review.notice = None,
                Ok(FlowRunDisposition::Discarded(reason)) => {
                    review.session.cancel(&worker.id);
                    review.notice = Some(Notice::Worker(format!("{reason:?}")));
                }
                Err(error) => review.notice = Some(Notice::Package(error)),
            },
            Err(_) => {
                review.session.cancel(&worker.id);
                review.notice = Some(Notice::Worker("studio.pr76_review.worker_panicked".into()));
            }
        }
    }
}

impl Review {
    pub(super) fn open(project: &StudioReadOnlyProject) -> rf_types::RfResult<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Ok(Self {
            session: Pr76ReviewSession::open(project)?,
            files: Default::default(),
            page: egui::Id::new(("pr76-review", NEXT.fetch_add(1, Ordering::Relaxed))),
            original: false,
            selected: None,
            notice: None,
        })
    }

    fn start(&mut self, project: &Path) -> Option<Worker> {
        let (manifest, payload) = self.files.paths(project);
        self.selected = None;
        self.notice = None;
        let job = match self.session.prepare(&manifest, &payload) {
            Ok(job) => job,
            Err(error) => {
                self.notice = Some(Notice::Package(error));
                return None;
            }
        };
        let id = job.run_id().clone();
        match Worker::spawn(job) {
            Ok(worker) => Some(worker),
            Err(error) => {
                self.session.cancel(&id);
                self.notice = Some(Notice::Worker(error.to_string()));
                None
            }
        }
    }

    fn recheck(&mut self) {
        if let Err(error) = self.session.revalidate_package() {
            self.notice = Some(Notice::Package(error));
            self.selected = None;
        }
    }

    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        l: Locale,
        busy: bool,
        worker: Option<&Worker>,
    ) -> Action {
        let mut action = Action::None;
        ui.horizontal_wrapped(|ui| {
            ui.heading(tr(l, "PR76 · 只读工程", "PR76 · Read-only project"));
            if h3::button(ui, tr(l, "返回工作区", "Return to workspace")).clicked() {
                action = Action::Close;
                return;
            }
            let page = if self.original {
                tr(l, "返回运行页", "Back to run")
            } else {
                tr(l, "工程原文", "Project source")
            };
            if h3::button(ui, page).clicked() {
                self.original = !self.original;
            }
            if let Some(worker) = worker.filter(|w| self.session.pending() == Some(&w.id)) {
                ui.spinner();
                let cancel = ui.push_id(("pr76-cancel", worker.handle.thread().id()), |ui| {
                    h3::button(ui, tr(l, "取消计算 (Esc)", "Cancel run (Esc)"))
                });
                if cancel.inner.clicked() {
                    action = Action::Cancel;
                }
            } else if busy {
                ui.spinner();
                ui.label(tr(l, "等待后台任务结束", "Waiting for background work"));
            } else if !self.original {
                let can_run = self.files.complete();
                let run = ui.add_enabled(
                    can_run,
                    egui::Button::new(
                        egui::RichText::new(tr(l, "运行 PR76 (F5)", "Run PR76 (F5)"))
                            .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(21, 122, 91)),
                );
                h3::reveal_focus(&run);
                if can_run && (run.clicked() || pressed(ui.ctx(), egui::Key::F5)) {
                    action = Action::Run;
                }
                if self.session.package().is_some()
                    && h3::button(ui, tr(l, "复核物性包", "Recheck package")).clicked()
                {
                    self.recheck();
                }
            }
        });
        action
    }

    fn summary(&self, ui: &mut egui::Ui, l: Locale, path: &Path) {
        let doc = self.session.document();
        let sheet = &doc.flowsheet;
        ui.horizontal_wrapped(|ui| {
            ui.strong(&doc.metadata.title);
            ui.label(format!(
                "{} · v4 · {} {}",
                doc.metadata.document_id,
                tr(l, "修订", "Revision"),
                doc.revision
            ));
            ui.code(self.session.plan().method_version_label());
        });
        ui.collapsing(
            tr(l, "工程路径与快照", "Project path and snapshot"),
            |ui| {
                ui.label(path.display().to_string());
                ui.label(format!("SHA-256  {}", self.session.file_sha256()));
            },
        );
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr(l, "组分", "Components"));
            for (id, component) in &sheet.components {
                ui.label(format!("{} ({id})", component.name));
            }
        });
        ui.horizontal_wrapped(|ui| {
            let heat = match self.session.plan() {
                Pr76FlowPlan::Acyclic { heat_duties_w, .. } => heat_duties_w,
                Pr76FlowPlan::SingleTearRecycle(options) => {
                    ui.strong(tr(l, "撕裂流股", "Tear stream"));
                    ui.label(options.tear.stream_id.as_str());
                    ui.label(format!(
                        "{} {}",
                        tr(l, "迭代上限", "Iteration limit"),
                        options.max_iteration_evaluations
                    ));
                    &options.heat_duties_w
                }
            };
            if !heat.is_empty() {
                ui.strong(tr(l, "热负荷", "Heat duty"));
                for (id, duty) in heat {
                    ui.label(format!("{id}  {duty} W"));
                }
            }
        });
    }
}
