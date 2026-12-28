//! Editor readouts borrow the accepted acyclic result. Never retain a numeric
//! copy on a widget, use a draft as a source, or read a generic run snapshot.
use super::*;
use locale::tr;
use rf_model::MaterialStreamState;
use rf_solver::SolveSnapshot;
use rf_types::{
    UnitId,
    units::{MeasurementUnit, QuantityKind},
};

mod unit;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::studio_gui_shell) enum ReadingState {
    Unavailable,
    Current,
    AppliedWithDrafts,
}

impl Controller {
    pub(super) fn snapshot(&self) -> Option<&SolveSnapshot> {
        match &self.session.state().result {
            Some(Outcome::Acyclic(snapshot)) => Some(snapshot),
            _ => None,
        }
    }

    pub(in crate::studio_gui_shell) fn stream(
        &self,
        id: &StreamId,
    ) -> Option<&MaterialStreamState> {
        self.snapshot()?.stream(id)
    }
}

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn begin_pr76_pass(
        &mut self,
        ctx: &egui::Context,
    ) -> ReadingState {
        if self.pr76_auto.trace.is_some() {
            let editing = self.is_pr76_authoring();
            if let Some(trace) = &mut self.pr76_auto.trace {
                trace.begin_pass(ctx, editing);
            }
        }
        self.pr76_reading_state()
    }

    // A detail editor can commit after the toolbar, inspector and bottom panel
    // have painted. Run the normal reconciliation before deciding to repaint.
    pub(in crate::studio_gui_shell) fn finish_pr76_pass(
        &mut self,
        ctx: &egui::Context,
        before: ReadingState,
    ) {
        self.finish_pr76_frame(ctx);
        if before != ReadingState::Unavailable && before != self.pr76_reading_state() {
            ctx.request_discard("PR76 result or applied input caption changed during editing");
            ctx.request_repaint();
        }
        if self.pr76_auto.trace.is_some()
            && self.is_pr76_authoring()
            && !ctx.will_discard()
            && let Some(trace) = &mut self.pr76_auto.trace
        {
            trace.output();
        }
    }

    pub(in crate::studio_gui_shell) fn pr76_reading_state(&self) -> ReadingState {
        if self.pr76_auto.snapshot().is_none() {
            ReadingState::Unavailable
        } else if self.pr76_inputs_pending() {
            ReadingState::AppliedWithDrafts
        } else {
            ReadingState::Current
        }
    }

    pub(in crate::studio_gui_shell) fn pr76_reading_note(&self) -> String {
        let l = self.locale;
        match self.pr76_reading_state() {
            ReadingState::Unavailable => return self.pr76_unavailable_reason(),
            ReadingState::Current => return tr(l, "当前求解结果", "Current solve result").into(),
            ReadingState::AppliedWithDrafts => {}
        }
        let mut note = tr(l, "读数对应已应用工况", "Results reflect applied inputs").to_owned();
        let workspace = &self.platform_host.modeling_inputs().workspace;
        if let FlowPlanConfiguration::Pr76 { heat_duties_w } = workspace.flow_plan.current() {
            let mut append = |id: &UnitId, watts: f64| {
                let duty =
                    rf_ui::format_quantity(watts, QuantityKind::Power, MeasurementUnit::Kilowatt)
                        .unwrap_or_else(|_| format!("{watts} W"));
                note.push_str(&format!(" · {id} {duty}"));
            };
            if heat_duties_w.len() == 1
                && let Some((id, watts)) = heat_duties_w.first_key_value()
            {
                append(id, *watts);
            } else {
                for id in self.pr76_drafts().pending_units() {
                    if let Some(watts) = heat_duties_w.get(id) {
                        append(id, *watts);
                    }
                }
            }
        }
        note
    }

    fn pr76_unavailable_reason(&self) -> String {
        let l = self.locale;
        let auto = &self.pr76_auto;
        if auto.busy() {
            return auto.status(l, false).into();
        }
        if let Some(reason) = self.pr76_basis.binding_failure() {
            return reason.to_owned();
        }
        if let Some(issue) = &auto.session.state().issue {
            return tr(l, &issue.zh, &issue.en).into();
        }
        if let Some(failure) = &auto.session.state().failure {
            let reason = match failure {
                Failure::Worker(message) => message,
                Failure::Run(failure) => match failure {
                    Pr76RunFailure::Package(p) => p.kind.diagnostic_code(),
                    Pr76RunFailure::MissingEnthalpy(e) => {
                        e.context().diagnostic_code().unwrap_or(e.message())
                    }
                    Pr76RunFailure::Solve(s) => s
                        .error()
                        .context()
                        .diagnostic_code()
                        .unwrap_or(s.error().message()),
                },
            };
            return format!("{} · {reason}", tr(l, "计算失败", "Calculation failed"));
        }
        match auto.session.state().mode {
            Mode::Review => tr(l, "查阅中，尚未计算", "Reviewing, not yet run"),
            Mode::Paused => tr(l, "已暂停", "Paused"),
            Mode::Auto if self.pr76_inputs_pending() => tr(l, "等待处理草稿", "Waiting for edits"),
            Mode::Auto => tr(l, "等待计算", "Waiting to run"),
        }
        .into()
    }

    pub(in crate::studio_gui_shell) fn pr76_flow_text(&self, id: &StreamId) -> String {
        reading(
            self.pr76_auto.stream(id).map(|s| s.total_molar_flow_mol_s),
            "mol/s",
        )
    }

    fn stream_text(stream: Option<&MaterialStreamState>) -> String {
        let t = reading(stream.map(|s| s.temperature_k), "K");
        let p = reading(stream.map(|s| s.pressure_pa), "Pa");
        let flow = reading(stream.map(|s| s.total_molar_flow_mol_s), "mol/s");
        format!("{t} · {p} · {flow}")
    }

    pub(in crate::studio_gui_shell) fn render_pr76_stream_readings(
        &self,
        ui: &mut egui::Ui,
        id: &StreamId,
    ) {
        ui.small(egui::RichText::new(self.pr76_reading_note()).strong());
        ui.label(Self::stream_text(self.pr76_auto.stream(id)));
    }

    pub(in crate::studio_gui_shell) fn render_pr76_canvas_status(&mut self, ui: &mut egui::Ui) {
        if self.is_pr76_authoring() && !self.platform_host.document().flowsheet.streams.is_empty() {
            self.sync_pr76_inputs();
            let note = egui::RichText::new(self.pr76_reading_note()).small();
            ui.add(egui::Label::new(note).truncate());
        }
    }
}

fn reading(value: Option<f64>, unit: &str) -> String {
    match value {
        Some(value) => format!(
            "{} {unit}",
            project_read_only::pr76::results::number_text(value)
        ),
        None => format!("— {unit}"),
    }
}
