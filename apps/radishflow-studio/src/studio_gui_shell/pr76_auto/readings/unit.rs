//! A unit owns its material ports. The two downstream shortcuts are specific
//! to the v17 example and never create project watch items or object identities.
use super::*;
use radishflow_studio::modeling_specifications::SpecificationTarget;
use rf_app::FlowsheetDocument;
use rf_model::{Flowsheet, UnitNode};
use rf_types::{PortDirection, PortKind};

fn sample_heater(doc: &FlowsheetDocument, unit: &UnitNode) -> bool {
    let flow = &doc.flowsheet;
    unit.kind == "heater"
        && unit.id.as_str() == "u-heater"
        && doc.metadata.document_id.as_str() == "doc-pr76-acyclic"
        && flow
            .components
            .keys()
            .map(|id| id.as_str())
            .eq(["comp-a", "comp-b", "comp-c", "comp-d"])
        && matches!(
            flow.thermo.property_package_id(),
            None | Some("synthetic-quaternary-v17")
        )
}

fn connected(unit: &UnitNode, direction: PortDirection, port: &str, stream: &str) -> bool {
    unit.ports.iter().any(|p| {
        p.kind == PortKind::Material
            && p.direction == direction
            && p.name == port
            && p.stream_id.as_ref().is_some_and(|id| id.as_str() == stream)
    })
}

// Resolve both ends of each connection. A remaining flash elsewhere in the
// project must not silently become the heater's downstream result.
fn sample_flash<'a>(flow: &'a Flowsheet, heater: &UnitNode) -> Option<&'a UnitNode> {
    use PortDirection::{Inlet, Outlet};
    let valve = flow.units.get(&UnitId::from("u-valve"))?;
    let flash = flow.units.get(&UnitId::from("u-flash"))?;
    (valve.kind == "valve"
        && flash.kind == "flash_drum"
        && flow.streams.contains_key(&StreamId::from("s-heated"))
        && flow.streams.contains_key(&StreamId::from("s-throttled"))
        && connected(heater, Outlet, "outlet", "s-heated")
        && connected(valve, Inlet, "inlet", "s-heated")
        && connected(valve, Outlet, "outlet", "s-throttled")
        && connected(flash, Inlet, "inlet", "s-throttled"))
    .then_some(flash)
}

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn render_pr76_unit_readings(
        &mut self,
        ui: &mut egui::Ui,
        id: &UnitId,
    ) {
        if !self.is_pr76_authoring() || self.read_only_project.is_some() {
            return;
        }
        self.sync_pr76_inputs();
        let doc = self.platform_host.document();
        let flow = &doc.flowsheet;
        let Some(unit) = flow.units.get(id) else {
            return;
        };
        let sample = sample_heater(doc, unit);
        let l = self.locale;
        let mut locate = None;
        ui.separator();
        ui.strong(tr(l, "设备自身结果", "Unit results"));
        ui.small(self.pr76_reading_note());
        for port in unit.ports.iter().filter(|p| p.kind == PortKind::Material) {
            let role = match (port.direction, port.name.as_str()) {
                (PortDirection::Inlet, "inlet") => tr(l, "入口", "Inlet"),
                (PortDirection::Outlet, "outlet") => tr(l, "出口", "Outlet"),
                (PortDirection::Outlet, "vapor") => tr(l, "气相出口", "Vapor outlet"),
                (PortDirection::Outlet, "liquid") => tr(l, "液相出口", "Liquid outlet"),
                _ => port.name.as_str(),
            };
            let Some(stream) = &port.stream_id else {
                ui.small(format!("{role} · {}", tr(l, "未连接", "Unconnected")));
                ui.label(Self::stream_text(None));
                continue;
            };
            let tag = match (sample, port.direction, stream.as_str()) {
                (true, PortDirection::Inlet, "s-feed") => " · S-01",
                (true, PortDirection::Outlet, "s-heated") => " · S-02",
                _ => "",
            };
            let present = flow.streams.contains_key(stream);
            if self.port_link(ui, id, &format!("{role}{tag}"), stream, present) {
                locate = Some(stream.clone());
            }
            if present {
                ui.label(Self::stream_text(self.pr76_auto.stream(stream)));
            } else {
                ui.label(Self::stream_text(None));
                ui.small(tr(l, "流股已不存在", "Stream no longer exists"));
            }
        }
        if unit.kind == "heater" {
            let duty = self
                .pr76_auto
                .snapshot()
                .and_then(|s| s.steps.iter().find(|step| &step.unit_id == id))
                .and_then(|step| step.energy_balance.as_ref())
                .map(|balance| balance.heat_duty_w);
            let label = tr(l, "实际热负荷", "Actual heat duty");
            ui.label(format!("{label} · {}", reading(duty, "W")));
            if duty.is_none() && self.pr76_auto.snapshot().is_some() {
                ui.small(tr(l, "本次计算缺少热量衡算", "No heat balance in this run"));
            }
        }
        if sample && let Some(target) = self.render_sample_outlets(ui, flow, unit) {
            locate = Some(target);
        }
        if let Some(stream) = locate
            && self.focus_input_target(SpecificationTarget::Stream(stream))
        {
            Self::consume_link_activation(ui);
            ui.ctx().request_repaint();
        }
    }

    fn render_sample_outlets(
        &self,
        ui: &mut egui::Ui,
        flow: &Flowsheet,
        unit: &UnitNode,
    ) -> Option<StreamId> {
        let l = self.locale;
        let mut locate = None;
        ui.separator();
        ui.strong(tr(l, "关注结果", "Watched results"));
        ui.small(tr(
            l,
            "样例 · V-101 闪蒸出口 · u-flash",
            "Example · V-101 flash outlets · u-flash",
        ));
        let flash = sample_flash(flow, unit);
        if flash.is_none() {
            ui.small(tr(
                l,
                "样例下游连接已变化",
                "Example downstream path has changed",
            ));
        }
        for (role, port, expected) in [
            (tr(l, "气相 · S-04", "Vapor · S-04"), "vapor", "s-vap"),
            (tr(l, "液相 · S-05", "Liquid · S-05"), "liquid", "s-liq"),
        ] {
            let stream = StreamId::from(expected);
            let attached = flash
                .is_some_and(|u| connected(u, PortDirection::Outlet, port, expected))
                && flow.streams.contains_key(&stream);
            if self.port_link(ui, &unit.id, role, &stream, attached) {
                locate = Some(stream.clone());
            }
            if attached {
                ui.label(self.pr76_flow_text(&stream));
            } else {
                ui.label("— mol/s");
                if flash.is_some() {
                    ui.small(tr(
                        l,
                        "样例出口流股缺失或已改接",
                        "Example outlet missing or reconnected",
                    ));
                }
            }
        }
        locate
    }

    fn port_link(
        &self,
        ui: &mut egui::Ui,
        unit: &UnitId,
        role: &str,
        id: &StreamId,
        attached: bool,
    ) -> bool {
        let l = self.locale;
        let available = attached && self.pr76_auto.stream(id).is_some();
        let enabled = available && self.pr76_controls_enabled();
        let key = (
            "pr76-port",
            self.pr76_auto.session.state().result_id,
            unit,
            role,
            id,
            enabled,
        );
        let clicked = ui
            .horizontal_wrapped(|ui| {
                ui.small(egui::RichText::new(role).strong());
                ui.push_id(key, |ui| {
                    let text = format!("{} {id}", tr(l, "定位", "Locate"));
                    ui.add_enabled(enabled, egui::Button::new(text).small())
                        .clicked()
                })
                .inner
            })
            .inner;
        if attached && !available && self.pr76_auto.snapshot().is_some() {
            ui.small(tr(
                l,
                "本次计算没有该流股的结果",
                "No result for this stream in this run",
            ));
        }
        clicked && enabled
    }
}
