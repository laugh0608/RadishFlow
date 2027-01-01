//! Exercise applied inputs through actual case storage, wire and history.
use super::*;
use EquipmentMode as Mode;
use EquipmentTarget::{Duty, Pressure, Temperature};
use PlacementKind::{FlashDrum, Heater, Valve};
use topology::{port, wire};

mod automatic;

impl Client {
    pub(super) fn device_draft(&self, id: &str) -> &DraftView {
        self.view
            .drafts
            .iter()
            .find(|d| d.unit_id == id && d.field == FieldKey::Equipment)
            .unwrap()
    }

    fn equipment(&self, id: &str) -> &EquipmentDraftView {
        self.device_draft(id).equipment.as_deref().unwrap()
    }

    fn applied_unit(&self, id: &str) -> &UnitView {
        self.model().units.iter().find(|u| u.id == id).unwrap()
    }

    fn unit_edit(&self, id: &str, edit: EquipmentEdit) -> Command {
        EditEquipment {
            unit_id: id.into(),
            draft_id: self.device_draft(id).draft_id.clone(),
            edit,
        }
    }

    fn choose(&mut self, id: &str, mode: Mode) {
        self.ok(self.unit_edit(id, EquipmentEdit::Mode { mode }));
        assert_eq!(self.equipment(id).mode, mode);
    }

    pub(super) fn replace_equipment(&mut self, id: &str, target: EquipmentTarget, text: &str) {
        self.ok(self.unit_edit(
            id,
            EquipmentEdit::Cell {
                target,
                edit: FeedEdit::Replace { text: text.into() },
            },
        ));
    }

    fn change_unit(&self, id: &str, target: EquipmentTarget, unit: &str) -> Command {
        self.unit_edit(
            id,
            EquipmentEdit::Cell {
                target,
                edit: FeedEdit::Switch { unit: unit.into() },
            },
        )
    }

    fn submission_for(&self, id: &str, intent: ApplyIntent) -> Command {
        ApplyDraft {
            submission_id: self.device_draft(id).submission_id.clone().unwrap(),
            intent,
        }
    }

    fn submit_unit(&mut self, id: &str) {
        self.ok(self.submission_for(id, ApplyIntent::Apply));
        assert!(!self.device_draft(id).dirty);
        self.quiet_model();
    }

    pub(super) fn enter_kw(&mut self, id: &str, kw: &str) {
        self.ok(self.change_unit(id, Duty, "kW"));
        self.replace_equipment(id, Duty, kw);
        assert!(self.device_draft(id).can_duty_enter);
        self.ok(self.submission_for(id, ApplyIntent::DutyEnter));
        self.quiet_model();
    }
}

#[test]
fn heater_modes_are_atomic_across_document_plan_and_two_independent_drafts() {
    let mut c = fresh();
    c.create_blank("热规格");
    let a = c.place(Heater, 0., 0.);
    let b = c.place(Heater, 300., 0.);
    let before = c.model().revision;
    assert_eq!(c.equipment(&a).mode, Mode::Unspecified);
    c.choose(&a, Mode::Duty);
    assert!(c.device_draft(&a).submission_id.is_none());
    c.replace_equipment(&a, Duty, "0");
    assert!(!c.device_draft(&a).can_duty_enter);
    c.reject(c.submission_for(&a, ApplyIntent::DutyEnter));
    let old = c.submission_for(&a, ApplyIntent::Apply);
    c.choose(&b, Mode::Temperature);
    c.replace_equipment(&b, Temperature, "1e-");
    assert_eq!(c.view.controls.pending_drafts, 2);
    c.submit_unit(&a);
    assert_eq!(c.model().revision, before);
    assert_eq!(c.applied_unit(&a).heat_duty_w, Some(0.));
    assert!(c.applied_unit(&b).outlet_temperature_k.is_none());
    c.reject(old);
    assert_eq!(c.equipment(&b).temperature.as_ref().unwrap().text, "1e-");
    c.reject(c.change_unit(&b, Temperature, "°C"));
    assert_eq!(c.equipment(&b).temperature.as_ref().unwrap().text, "1e-");
    c.ok(DiscardDraft {
        draft_id: c.device_draft(&b).draft_id.clone(),
    });
    c.enter_kw(&a, "-2.5");
    assert_eq!(c.applied_unit(&a).heat_duty_w, Some(-2500.));
    assert_eq!(c.model().revision, before);
    c.choose(&a, Mode::Temperature);
    c.ok(c.change_unit(&a, Temperature, "°C"));
    c.replace_equipment(&a, Temperature, "50");
    c.choose(&a, Mode::Duty);
    assert!(!c.device_draft(&a).dirty);
    c.choose(&a, Mode::Temperature);
    assert_eq!(c.equipment(&a).temperature.as_ref().unwrap().text, "50");
    c.replace_equipment(&a, Pressure, "2 MPa");
    c.submit_unit(&a);
    let t = c.applied_unit(&a);
    assert_eq!(
        (t.heat_duty_w, t.outlet_temperature_k, t.outlet_pressure_pa),
        (None, Some(323.15), Some(2e6))
    );
    c.back();
    let d = c.applied_unit(&a);
    assert_eq!(
        (d.heat_duty_w, d.outlet_temperature_k, d.outlet_pressure_pa),
        (Some(-2500.), None, None)
    );
    c.forward();
    c.choose(&a, Mode::Unspecified);
    c.submit_unit(&a);
    let cleared = c.applied_unit(&a);
    assert_eq!(
        (
            cleared.heat_duty_w,
            cleared.outlet_temperature_k,
            cleared.outlet_pressure_pa
        ),
        (None, None, Some(2e6))
    );
    c.save_managed();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert_eq!(c.equipment(&a).applied_mode, Mode::Unspecified);
    assert_eq!(c.applied_unit(&a).outlet_pressure_pa, Some(2e6));
    c.quiet_model();
}

#[test]
fn flash_partial_tp_never_becomes_adiabatic_on_save_or_reopen() {
    let mut c = fresh();
    c.create_blank("闪蒸模式");
    let id = c.place(FlashDrum, 0., 40.);
    c.choose(&id, Mode::Temperature);
    c.replace_equipment(&id, Pressure, "2 MPa");
    assert_eq!(c.equipment(&id).effective_pressure_pa, Some(2e6));
    assert!(c.device_draft(&id).submission_id.is_none());
    assert!(
        c.equipment(&id)
            .temperature
            .as_ref()
            .unwrap()
            .error
            .is_some()
    );
    c.save_managed();
    assert!(c.device_draft(&id).dirty);
    assert_eq!(c.applied_unit(&id).outlet_pressure_pa, None);
    c.leave(CloseChoice::Discard);
    c.list();
    c.open_entry();
    assert_eq!(c.equipment(&id).mode, Mode::Unspecified);
    c.choose(&id, Mode::Temperature);
    c.replace_equipment(&id, Temperature, "318 K");
    c.replace_equipment(&id, Pressure, "2050 kPa");
    c.submit_unit(&id);
    c.choose(&id, Mode::Adiabatic);
    c.submit_unit(&id);
    assert_eq!(c.applied_unit(&id).outlet_temperature_k, None);
    assert_eq!(c.applied_unit(&id).outlet_pressure_pa, Some(2_050_000.));
    c.choose(&id, Mode::Unspecified);
    c.submit_unit(&id);
    assert!(c.applied_unit(&id).outlet_pressure_pa.is_none());
    c.back();
    assert_eq!(c.equipment(&id).mode, Mode::Adiabatic);
    c.back();
    assert_eq!(c.equipment(&id).mode, Mode::Temperature);
    assert_eq!(c.applied_unit(&id).outlet_temperature_k, Some(318.));
    c.quiet_model();
}

#[test]
fn complete_train_rechecks_valve_and_stays_paused_through_repair_save_and_rebinding() {
    let mut c = fresh();
    c.create_blank("四单元");
    let feed = c.place(PlacementKind::Feed, -200., 10.);
    let heater = c.place(Heater, 0., 10.);
    let valve = c.place(Valve, 200., 10.);
    let flash = c.place(FlashDrum, 400., 10.);
    c.commit_edit(wire(&feed, &heater));
    c.commit_edit(wire(&heater, &valve));
    c.commit_edit(wire(&valve, &flash));
    for end in ["liquid", "vapor"] {
        c.commit_edit(TopologyEdit::Connect {
            source: port(&flash, end),
            sink: None,
        });
    }
    assert_eq!(c.equipment(&heater).inlet_pressure_pa, None);
    assert_eq!(c.equipment(&valve).inlet_pressure_pa, None);
    c.replace_equipment(&valve, Pressure, "2 MPa");
    c.submit_unit(&valve);
    c.choose(&heater, Mode::Duty);
    c.replace_equipment(&heater, Duty, "35 kW");
    c.submit_unit(&heater);
    c.select_basis(&["comp-a", "comp-b", "comp-c", "comp-d"]);
    c.specify(&feed, "20\t25\t20\t35");
    assert_eq!(c.equipment(&heater).effective_pressure_pa, Some(5e6));
    assert_eq!(c.equipment(&valve).inlet_pressure_pa, Some(5e6));
    c.replace_equipment(&heater, Pressure, "1.8 MPa");
    c.submit_unit(&heater);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(!c.view.controls.can_resume);
    assert!(c.equipment(&valve).pressure.error.is_some());
    assert!(c.equipment(&valve).effective_pressure_pa.is_none());
    assert_eq!(c.applied_unit(&valve).outlet_pressure_pa, Some(2e6));
    c.replace_equipment(&valve, Pressure, "1.9 MPa");
    assert!(c.device_draft(&valve).submission_id.is_none());
    c.replace_equipment(&valve, Pressure, "");
    c.ok(c.change_unit(&valve, Pressure, "kPa"));
    assert_eq!(c.equipment(&valve).effective_pressure_pa, Some(1.8e6));
    c.submit_unit(&valve);
    assert_eq!(c.applied_unit(&valve).outlet_pressure_pa, None);
    c.back();
    assert!(c.equipment(&valve).pressure.error.is_some());
    c.back();
    assert_eq!(c.equipment(&valve).inlet_pressure_pa, Some(5e6));
    assert!(c.equipment(&valve).pressure.error.is_none());
    c.choose(&flash, Mode::Adiabatic);
    c.replace_equipment(&flash, Pressure, "2 MPa");
    c.submit_unit(&flash);
    assert!(c.view.controls.can_resume);
    let saved = c.model().clone();
    c.upgrade();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert_eq!(c.model(), &saved);
    assert_eq!(
        c.view.controls.preflight.as_ref().unwrap().binding,
        PreflightStatus::Missing
    );
    c.reject(ResumeAuto);
    c.select_basis(&["comp-a", "comp-b", "comp-c", "comp-d"]);
    assert_eq!(c.equipment(&valve).effective_pressure_pa, Some(2e6));
    assert!(c.view.issue.is_none(), "{:?}", c.view.issue);
    c.quiet_model();
    assert!(c.view.controls.can_resume && c.view.controls.reviewing_saved);
    c.ok(ResumeAuto);
    c.settle();
    assert!(!c.view.controls.reviewing_saved);
    let readings = &c.view.result.as_ref().unwrap().readings;
    assert_eq!((readings.steps.len(), readings.streams.len()), (4, 5));
    let stream = |outlet: &str| {
        let id = c.bound(&flash, outlet).unwrap();
        readings.streams.iter().find(|s| s.id == id).unwrap()
    };
    let liquid = stream("liquid");
    let vapor = stream("vapor");
    assert_eq!((liquid.pressure_pa, vapor.pressure_pa), (2e6, 2e6));
    assert!((liquid.total_molar_flow_mol_s + vapor.total_molar_flow_mol_s - 10.).abs() < 1e-9);
}

#[test]
fn edits_reject_foreign_ids_inactive_cells_invalid_modes_and_sample_workflows() {
    let mut c = fresh();
    c.create_blank("审阅");
    let h = c.place(Heater, 0., 10.);
    let v = c.place(Valve, 300., 10.);
    let old = c.device_draft(&h).clone();
    let change = |target, text: &str| EquipmentEdit::Cell {
        target,
        edit: FeedEdit::Replace { text: text.into() },
    };
    c.reject(EditEquipment {
        unit_id: v.clone(),
        draft_id: old.draft_id.clone(),
        edit: change(Pressure, "5"),
    });
    c.reject(c.unit_edit(&h, change(Duty, "35 kW")));
    c.reject(c.unit_edit(
        &h,
        EquipmentEdit::Mode {
            mode: Mode::Adiabatic,
        },
    ));
    c.reject(c.unit_edit(&v, change(Temperature, "310")));
    c.reject(c.unit_edit(&v, EquipmentEdit::Mode { mode: Mode::Duty }));
    c.reject(c.unit_edit(&v, change(Pressure, &"9".repeat(1025))));
    c.reject(c.change_unit(&v, Pressure, "kW"));
    c.reject(UpdateDraft {
        draft_id: old.draft_id.clone(),
        field: FieldKey::Equipment,
        text: "20".into(),
    });
    assert_eq!(c.device_draft(&h), &old);
    assert_eq!(c.view.controls.pending_drafts, 0);
    let command = c.unit_edit(&h, EquipmentEdit::Mode { mode: Mode::Duty });
    let mut json = serde_json::to_value(&command).unwrap();
    assert_eq!(json["command"], "edit_equipment");
    json["payload"]["edit"]["outletPressurePa"] = 2000.into();
    assert!(serde_json::from_value::<Command>(json).is_err());
    c.ok(command.clone());
    c.reject(command);
    c.quiet_model();
    let mut sample = fresh();
    sample.create("示例权限");
    assert!(sample.view.drafts.iter().all(|d| d.equipment.is_none()));
    sample.reject(EditEquipment {
        draft_id: sample.draft(Heat).draft_id.clone(),
        unit_id: "u-heater".into(),
        edit: change(Pressure, "2 MPa"),
    });
}

#[test]
fn source_review_survives_equipment_edits_and_reopen_without_overwriting_the_recipe() {
    let mut c = fresh();
    c.create_blank("原配方");
    let feed = c.place(PlacementKind::Feed, -200., 20.);
    let other = c.place(PlacementKind::Feed, -200., 220.);
    let heater = c.place(Heater, 0., 10.);
    let valve = c.place(Valve, 200., 10.);
    let stream = c.commit_edit(wire(&feed, &valve)).stream_id.unwrap();
    c.select_basis(&["comp-a", "comp-b"]);
    c.specify(&feed, "70\t30");
    let applied = |c: &Client| {
        c.model()
            .streams
            .iter()
            .find(|s| s.id == stream)
            .unwrap()
            .feed
            .clone()
            .unwrap()
    };
    let before = applied(&c);
    let previous = c.unit_edit(
        &valve,
        EquipmentEdit::Cell {
            target: Pressure,
            edit: FeedEdit::Replace {
                text: "5 MPa".into(),
            },
        },
    );
    c.commit_edit(topology::bind(&stream, &heater, &valve));
    c.reject(previous);
    assert_eq!(c.equipment(&valve).inlet_pressure_pa, None);
    c.choose(&heater, Mode::Temperature);
    c.replace_equipment(&heater, Temperature, "368 K");
    c.replace_equipment(&heater, Pressure, "3 MPa");
    c.submit_unit(&heater);
    assert_eq!(c.equipment(&valve).inlet_pressure_pa, Some(3e6));
    c.upgrade();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    c.select_basis(&["comp-a", "comp-b"]);
    c.commit_edit(topology::bind(&stream, &other, &valve));
    assert_eq!(applied(&c), before);
    let reviews = &c.view.controls.basis.as_ref().unwrap().reviews;
    assert_eq!(reviews.len(), 1);
    assert_eq!(
        (&reviews[0].unit_id, &reviews[0].stream_id),
        (&other, &stream)
    );
    assert!(reviews[0].review_id.is_some());
    c.quiet_model();
}
