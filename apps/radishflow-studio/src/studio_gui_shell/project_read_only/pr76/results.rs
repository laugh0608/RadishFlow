//! Only an accepted snapshot supplies numbers. The editor can also supply
//! current row identities without any values while waiting for a new result.

use crate::studio_gui_shell::{StudioShellLocale, locale::tr, project_read_only::h3};
use eframe::egui;
use rf_model::{Flowsheet, MaterialStreamState};
use rf_solver::{
    SolveSnapshot, UnitEnergyBalance, pr76_execution::Pr76FlowExecutionOutcome,
    pr76_recycle::Pr76RecycleResult,
};
use rf_types::{ComponentId, PhaseLabel, StreamId};

pub(in crate::studio_gui_shell) fn render(
    ui: &mut egui::Ui,
    l: StudioShellLocale,
    outcome: &Pr76FlowExecutionOutcome,
    selected: &mut Option<StreamId>,
) {
    let (streams, steps, overall) = match outcome {
        Pr76FlowExecutionOutcome::Acyclic(snapshot) => (&snapshot.streams, &snapshot.steps, None),
        Pr76FlowExecutionOutcome::Recycle(result) => {
            recycle_summary(ui, l, result);
            (
                &result.streams,
                &result.final_units,
                Some(&result.overall_energy_balance),
            )
        }
        Pr76FlowExecutionOutcome::Cancelled => return,
    };

    if let Some(stream) = stream_table(ui, l, streams, selected) {
        phase_details(ui, l, Some(stream), stream.overall_mole_fractions.keys());
    }
    let balances = steps.iter().filter_map(|step| {
        let balance = step.energy_balance.as_ref()?;
        Some((step.unit_id.as_str(), Some(balance)))
    });
    let overall = overall.map(|balance| (tr(l, "全流程", "Overall"), Some(balance)));
    energy_table(ui, l, balances.chain(overall));
}

/// Build the editor's layout from the live flowsheet, never from a previous
/// successful run. In particular the document's default TPZF is not a result.
pub(in crate::studio_gui_shell) fn render_editor_details(
    ui: &mut egui::Ui,
    l: StudioShellLocale,
    flow: &Flowsheet,
    snapshot: Option<&SolveSnapshot>,
    selected: Option<&StreamId>,
) {
    ui.scope(|ui| {
        // Grid uses interact_size.x as its minimum column width. Reserve the
        // longest fixed-point number (-9999999.123456) even when showing —.
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let width = ui.fonts(|fonts| fonts.glyph_width(&font, '0')) * 15.0;
        ui.spacing_mut().interact_size.x = width.ceil();
        let stream = selected.and_then(|id| snapshot?.stream(id));
        if !flow.streams.is_empty() {
            phase_details(ui, l, stream, flow.components.keys());
        }
        // Unit ID order stays stable even when no execution order exists yet.
        let balances: std::collections::BTreeMap<_, _> = snapshot
            .into_iter()
            .flat_map(|s| &s.steps)
            .filter_map(|step| Some((&step.unit_id, step.energy_balance.as_ref()?)))
            .collect();
        let units = flow
            .units
            .iter()
            .filter(|(_, unit)| unit.kind != "feed")
            .map(|(id, _)| (id.as_str(), balances.get(id).copied()));
        energy_table(ui, l, units);
    });
}

type Streams = std::collections::BTreeMap<StreamId, MaterialStreamState>;

pub(in crate::studio_gui_shell) fn stream_headers(l: StudioShellLocale) -> [&'static str; 6] {
    [
        tr(l, "流股 ID", "Stream ID"),
        tr(l, "温度 (K)", "Temperature (K)"),
        tr(l, "压力 (Pa)", "Pressure (Pa)"),
        tr(l, "流量 (mol/s)", "Flow (mol/s)"),
        tr(l, "摩尔焓 (J/mol)", "Molar enthalpy (J/mol)"),
        tr(l, "名称", "Name"),
    ]
}

pub(in crate::studio_gui_shell) fn stream_values(
    stream: Option<&MaterialStreamState>,
) -> [Option<f64>; 4] {
    let overall = stream.and_then(|s| s.phases.iter().find(|p| p.label == PhaseLabel::Overall));
    [
        stream.map(|s| s.temperature_k),
        stream.map(|s| s.pressure_pa),
        stream.map(|s| s.total_molar_flow_mol_s),
        overall.and_then(|p| p.molar_enthalpy_j_per_mol),
    ]
}

fn stream_table<'a>(
    ui: &mut egui::Ui,
    l: StudioShellLocale,
    streams: &'a Streams,
    selected: &mut Option<StreamId>,
) -> Option<&'a MaterialStreamState> {
    if selected.as_ref().is_none_or(|id| !streams.contains_key(id)) {
        *selected = streams.keys().next().cloned();
    }
    ui.strong(tr(l, "流股表", "Streams"));
    table(ui, "pr76-streams", |ui| {
        headers(ui, &stream_headers(l));
        for (id, row) in streams {
            let response = ui
                .push_id(id, |ui| {
                    ui.selectable_label(selected.as_ref() == Some(id), id.as_str())
                })
                .inner;
            h3::reveal_focus(&response);
            if response.clicked() {
                *selected = Some(id.clone());
            }
            for value in stream_values(Some(row)) {
                optional_number(ui, value);
            }
            ui.label(&row.name);
            ui.end_row();
        }
    });
    selected.as_ref().and_then(|id| streams.get(id))
}

fn energy_table<'a>(
    ui: &mut egui::Ui,
    l: StudioShellLocale,
    rows: impl Iterator<Item = (&'a str, Option<&'a UnitEnergyBalance>)>,
) {
    ui.add_space(6.0);
    ui.strong(tr(l, "能量衡算", "Energy balance"));
    table(ui, "pr76-energy", |ui| {
        headers(
            ui,
            &[
                tr(l, "设备 ID", "Unit ID"),
                tr(l, "入口焓流 (W)", "Inlet enthalpy (W)"),
                tr(l, "出口焓流 (W)", "Outlet enthalpy (W)"),
                tr(l, "热负荷 (W)", "Heat duty (W)"),
                tr(l, "残差 (W)", "Residual (W)"),
                tr(l, "归一化残差", "Scaled residual"),
            ],
        );
        for (name, balance) in rows {
            ui.label(name);
            optional_number(ui, balance.map(|b| b.inlet_enthalpy_flow_w));
            optional_number(ui, balance.map(|b| b.outlet_enthalpy_flow_w));
            optional_number(ui, balance.map(|b| b.heat_duty_w));
            optional_number(ui, balance.map(|b| b.residual_w));
            optional_number(ui, balance.map(|b| b.scaled_residual));
            ui.end_row();
        }
    });
}

// An absent outlet has placeholder fractions, even when they add up to one.
pub(in crate::studio_gui_shell) fn empty_outlet(stream: &MaterialStreamState) -> bool {
    stream.total_molar_flow_mol_s == 0.0 && stream.phases.is_empty()
}

pub(in crate::studio_gui_shell) fn empty_composition(l: StudioShellLocale) -> &'static str {
    tr(l, "零流量，组成无定义", "Zero flow, composition undefined")
}

pub(in crate::studio_gui_shell) fn phase_details<'a>(
    ui: &mut egui::Ui,
    l: StudioShellLocale,
    stream: Option<&MaterialStreamState>,
    components: impl Iterator<Item = &'a ComponentId>,
) {
    ui.add_space(6.0);
    let label = tr(l, "分相与组成", "Phases and composition");
    ui.strong(match stream {
        Some(s) => format!("{label} · {} · {}", s.id, s.name),
        None => format!("{label} · —"),
    });
    let phase = |label| stream?.phases.iter().find(|p| p.label == label);
    let overall = phase(PhaseLabel::Overall);
    let phases = [phase(PhaseLabel::Liquid), phase(PhaseLabel::Vapor)];
    let empty = stream.is_some_and(empty_outlet);
    if empty {
        ui.weak(empty_composition(l));
    } else if stream.is_some_and(|s| s.phases.is_empty()) {
        ui.weak(tr(
            l,
            "该流股没有分相数据。",
            "No phase data for this stream.",
        ));
    }
    table(ui, "pr76-phase-details", |ui| {
        headers(
            ui,
            &[
                tr(l, "属性", "Property"),
                tr(l, "总体", "Overall"),
                tr(l, "液相", "Liquid"),
                tr(l, "气相", "Vapor"),
            ],
        );
        ui.label(tr(l, "相分率", "Phase fraction"));
        optional_number(ui, overall.map(|p| p.phase_fraction));
        for p in phases {
            optional_number(ui, p.map(|p| p.phase_fraction));
        }
        ui.end_row();
        ui.label(tr(l, "流量 (mol/s)", "Flow (mol/s)"));
        optional_number(ui, stream.map(|s| s.total_molar_flow_mol_s));
        for p in phases {
            optional_number(
                ui,
                p.zip(stream)
                    .map(|(p, s)| s.total_molar_flow_mol_s * p.phase_fraction),
            );
        }
        ui.end_row();
        ui.label(tr(l, "摩尔焓 (J/mol)", "Molar enthalpy (J/mol)"));
        for p in [overall, phases[0], phases[1]] {
            optional_number(ui, p.and_then(|p| p.molar_enthalpy_j_per_mol));
        }
        ui.end_row();
        for id in components {
            ui.label(format!("{} · {}", tr(l, "摩尔分数", "Mole fraction"), id));
            optional_number(
                ui,
                stream
                    .filter(|_| !empty)
                    .and_then(|s| s.overall_mole_fractions.get(id).copied()),
            );
            for p in phases {
                optional_number(ui, p.and_then(|p| p.mole_fractions.get(id).copied()));
            }
            ui.end_row();
        }
    });
}

fn recycle_summary(ui: &mut egui::Ui, l: StudioShellLocale, result: &Pr76RecycleResult) {
    let residual = &result.verification.residual;
    ui.strong(format!(
        "{} · {}",
        tr(l, "回流验证通过", "Recycle verified"),
        result.tear.stream_id,
    ));
    ui.label(format!(
        "{} {}  ·  {} {}",
        tr(l, "迭代次数（含验证）", "Iterations (incl. verification)"),
        result.trace.len(),
        tr(l, "加速步数", "Accelerated steps"),
        result.acceleration_steps_applied,
    ));
    ui.label(format!(
        "{} {:.4e} mol/s  ·  {} {:.4e} W  ·  {} {:.4e} Pa",
        tr(l, "最大组分残差", "Max. component residual"),
        residual.material.max_absolute_mol_s,
        tr(l, "焓流残差", "Enthalpy flow residual"),
        residual.enthalpy_flow_residual_w,
        tr(l, "压力残差", "Pressure residual"),
        residual.pressure_residual_pa,
    ));
    ui.separator();
}

fn table(ui: &mut egui::Ui, id: &str, rows: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        egui::Grid::new(id)
            .striped(true)
            .spacing([16.0, 5.0])
            .show(ui, rows);
    });
}

fn headers(ui: &mut egui::Ui, labels: &[&str]) {
    for label in labels {
        ui.strong(*label);
    }
    ui.end_row();
}

fn optional_number(ui: &mut egui::Ui, value: Option<f64>) {
    if let Some(value) = value {
        ui.monospace(number_text(value))
            .on_hover_text(value.to_string());
    } else {
        ui.weak("—");
    }
}

pub(in crate::studio_gui_shell) fn number_text(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else if (1e-3..1e7).contains(&value.abs()) {
        format!("{value:.6}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    } else {
        format!("{value:.5e}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::{Action, ActionRequest};
    use radishflow_studio::{
        StudioProjectOpen, pr76_review::Pr76ReviewSession, read_studio_project_for_review,
    };
    use std::path::Path;

    #[test]
    fn small_nonzero_readings_remain_distinct_from_zero() {
        assert_eq!(number_text(0.0), "0");
        assert_eq!(number_text(1e-5), "1.00000e-5");
        assert_eq!(number_text(1e-12), "1.00000e-12");
    }

    #[test]
    fn narrow_results_keep_the_selected_stream_across_keyboard_and_locale_changes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/automation/pr76-v17-synthetic");
        let StudioProjectOpen::ReadOnly(project) =
            read_studio_project_for_review(&root.join("acyclic.rfproj.json")).unwrap()
        else {
            panic!("expected a read-only project");
        };
        let mut session = Pr76ReviewSession::open(&project).unwrap();
        let job = session
            .prepare(
                &root.join("full-manifest.json"),
                &root.join("full-payload.json"),
            )
            .unwrap();
        assert_eq!(
            session.accept(job.execute(|_| {})).unwrap(),
            rf_app::FlowRunDisposition::Applied
        );
        let outcome = session.result().unwrap().outcome.as_ref().unwrap();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let frame = |locale, selected: &mut Option<StreamId>, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360.0, 960.0),
                )),
                focused: true,
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let width = ui.available_width();
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| render(ui, locale, outcome, selected));
                    assert!(ui.min_rect().width() <= width + 1.0);
                });
            })
            .platform_output
            .accesskit_update
            .unwrap()
        };
        let mut selected = Some(StreamId::new("stale"));
        let en = StudioShellLocale::En;
        let tree = frame(en, &mut selected, vec![]);
        assert_eq!(selected, Some(StreamId::new("s-feed")));
        let target = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("s-heated"))
            .unwrap()
            .0;
        frame(
            en,
            &mut selected,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::Focus,
                target,
                data: None,
            })],
        );
        frame(
            en,
            &mut selected,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: Some(egui::Key::Enter),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(selected, Some(StreamId::new("s-heated")));
        frame(StudioShellLocale::ZhCn, &mut selected, vec![]);
        assert_eq!(selected, Some(StreamId::new("s-heated")));
    }
}
