//! Exercise the v5 boundary independently of the v6 selection and save flows.
//! Some fixtures build a graph through the shared editor before sending wire actions.
use super::*;
use rf_model::MaterialStreamState;
use rf_store::sha256_hex;
use rf_ui::{
    BuiltinUnitKind, CanvasSuggestedMaterialConnection, CanvasSuggestedStreamBinding,
    SimulationMode, flow_plan::FlowPlanConfiguration,
};

impl Client {
    pub(super) fn create_blank(&mut self, name: &str) -> PathBuf {
        self.ok(CreateBlankCase { name: name.into() });
        self.finish(Outcome::Accepted);
        self.check_authoring();
        let entry = self.library_view().active.as_ref().unwrap();
        assert_eq!(entry.name, name.trim());
        assert_eq!(entry.generation, 0);
        assert!(!entry.differs_from_v0);
        let graph = self.view.graph.as_ref().unwrap();
        assert!(graph.units.is_empty() && graph.streams.is_empty());
        assert!(self.view.drafts.is_empty() && !self.view.controls.dirty);
        index(&self.root, &entry.case_id)
    }

    fn check_authoring(&self) {
        let library = self.library_view();
        assert!(library.active.as_ref().unwrap().authoring);
        assert!(library.history.is_none() && library.fork.is_none() && library.delivery.is_none());
        let graph = self.view.graph.as_ref().unwrap();
        assert!(graph.components.is_empty() && graph.property_package_id.is_none());
        assert!(self.view.package.bound.is_none() && self.view.package.candidate.is_none());
        assert!(self.view.result.is_none());
        assert!(
            self.view
                .issue
                .as_ref()
                .is_none_or(|issue| issue.code != "studio.pr76.basis_required")
        );
        let controls = &self.view.controls;
        assert_eq!(controls.phase, Phase::Idle);
        let expected = if controls.reviewing_saved {
            RunMode::Paused
        } else {
            RunMode::Auto
        };
        assert_eq!(controls.mode, expected);
        assert_eq!(controls.can_pause, expected == RunMode::Auto);
        assert!(controls.can_select_package && !controls.can_resume);
        let check = controls.preflight.as_ref().unwrap();
        assert_eq!(check.components, PreflightStatus::Missing);
        assert_eq!(check.binding, PreflightStatus::Missing);
        assert_eq!(check.status, PreflightStatus::Missing);
        assert_eq!(controls.basis.as_ref().unwrap().schema_version, 5);
        assert!(controls.run_id.is_none() && controls.copy_name.is_none());
        assert_eq!(controls.save_id.is_some(), controls.dirty);
    }

    pub(super) fn add_unit(&mut self, kind: BuiltinUnitKind) {
        let project = self.w.project.as_mut().unwrap();
        let at = project.app.workspace.document.metadata.updated_at + Duration::from_secs(1);
        project.app.create_builtin_unit(kind, at).unwrap();
        project.changed();
        self.ok(GetSnapshot);
        assert!(self.view.controls.dirty);
    }

    fn unfinished_graph(&mut self) {
        let project = self.w.project.as_mut().unwrap();
        let app = &mut project.app;
        let at = app.workspace.document.metadata.updated_at + Duration::from_secs(1);
        let feed = app.create_builtin_unit(BuiltinUnitKind::Feed, at).unwrap();
        let heater = app
            .create_builtin_unit(BuiltinUnitKind::Heater, at)
            .unwrap();
        app.create_builtin_unit(BuiltinUnitKind::Valve, at).unwrap();
        app.create_builtin_unit(BuiltinUnitKind::FlashDrum, at)
            .unwrap();
        let connection = CanvasSuggestedMaterialConnection {
            stream: CanvasSuggestedStreamBinding::Create {
                stream: MaterialStreamState::new("s1", "Feed"),
            },
            source_unit_id: feed.unit_id,
            source_port: "outlet".into(),
            sink_unit_id: Some(heater.unit_id),
            sink_port: Some("inlet".into()),
        };
        app.validate_explicit_material_connection(&connection)
            .unwrap();
        app.commit_material_connection(&connection, at).unwrap();
        project.changed();
        self.ok(GetSnapshot);
        let graph = self.view.graph.as_ref().unwrap();
        assert_eq!(graph.units.len(), 4);
        assert_eq!(graph.streams.len(), 1);
        assert!(self.view.controls.dirty);
        self.check_authoring();
    }
}

#[test]
fn blank_v0_survives_reload_close_and_cold_open_without_rewriting() {
    let mut c = fresh();
    let path = c.create_blank("  从零开始  ");
    let manifest = fs::read(&path).unwrap();
    let initial = json(&path);
    let v0 = path.with_file_name("v0.rfproj.json");
    let bytes = fs::read(&v0).unwrap();
    assert_eq!(initial["schemaVersion"], 5);
    assert_eq!(json(&v0)["schemaVersion"], 4);
    assert_eq!(initial["working"]["sha256"], sha256_hex(&bytes));
    assert_eq!(initial["working"]["generation"], 0);
    // Even guessing the private token cannot publish an untouched V0.
    let save_id = c.w.project.as_ref().unwrap().save_id.clone();
    assert_eq!(c.reject(SaveCopy { save_id }), stale().code);
    let graph = c.view.graph.clone();
    c.reattach();
    c.check_authoring();
    assert_eq!(c.view.graph, graph);
    c.ok(CloseCase);
    assert!(c.view.graph.is_none());
    let root = c.root.clone();
    drop(c);
    let mut c = Client::library(root, "26.12.3");
    assert_eq!(c.library_view().entries.len(), 1);
    assert!(c.library_view().entries[0].authoring);
    c.open_entry();
    c.check_authoring();
    assert_eq!(c.view.graph, graph);
    let workspace = &c.w.project.as_ref().unwrap().app.workspace;
    assert_eq!(workspace.solve_session.mode, SimulationMode::Hold);
    assert!(matches!(
        workspace.flow_plan.current(),
        FlowPlanConfiguration::Pr76 { heat_duties_w } if heat_duties_w.is_empty()
    ));
    assert_eq!(fs::read(&path).unwrap(), manifest);
    assert_eq!(fs::read(&v0).unwrap(), bytes);
    c.ok(CloseCase);
    c.create_blank("另一个空白");
    assert_ne!(
        graph.unwrap().document_id,
        c.view.graph.as_ref().unwrap().document_id
    );
}

#[test]
fn unfinished_graph_saves_to_a_working_copy_and_reopens_paused() {
    let mut c = fresh();
    let path = c.create_blank("未完成流程");
    let v0 = path.with_file_name("v0.rfproj.json");
    let original = fs::read(&v0).unwrap();
    let initial = json(&path);
    c.unfinished_graph();
    let old = c.view.controls.save_id.clone().unwrap();
    let graph = c.view.graph.clone();
    let workspace = &c.w.project.as_ref().unwrap().app.workspace;
    let document = workspace.document.clone();
    let plan = workspace.flow_plan.current().clone();
    c.reattach();
    assert_eq!(c.view.graph, graph);
    c.reject(SaveCopy { save_id: old });
    let used = c.view.controls.save_id.clone().unwrap();
    c.save_managed();
    c.check_authoring();
    c.reject(SaveCopy { save_id: used });
    let active = c.library_view().active.as_ref().unwrap();
    assert!(active.differs_from_v0);
    assert_eq!(active.generation, 1);
    let saved = json(&path);
    let working = &saved["working"];
    assert_eq!(saved["schemaVersion"], 5);
    assert_eq!(
        working["baseSnapshotId"],
        initial["working"]["baseSnapshotId"]
    );
    let digest = working["sha256"].as_str().unwrap();
    let body = path.with_file_name(format!("work-{digest}.rfproj.json"));
    assert_eq!(sha256_hex(&fs::read(&body).unwrap()), digest);
    assert_eq!(json(&body)["schemaVersion"], 4);
    c.ok(CloseCase);
    let root = c.root.clone();
    drop(c);
    let mut c = Client::library(root, "26.12.4");
    c.open_entry();
    c.check_authoring();
    assert_eq!(c.view.graph, graph);
    assert_eq!(c.view.controls.saved_sha256.as_deref(), Some(digest));
    let workspace = &c.w.project.as_ref().unwrap().app.workspace;
    assert_eq!(workspace.document, document);
    assert_eq!(workspace.flow_plan.current(), &plan);
    assert!(workspace.command_history.is_empty());
    c.add_unit(BuiltinUnitKind::Valve);
    let next = c.view.graph.clone();
    c.leave(CloseChoice::Save);
    assert_eq!(c.view.controls.phase, Phase::Saving);
    c.reattach();
    c.finish(Outcome::Accepted);
    assert!(c.view.graph.is_none());
    c.list();
    c.open_entry();
    c.check_authoring();
    assert_eq!(c.view.graph, next);
    let latest = json(&path);
    assert_eq!(latest["working"]["generation"], 2);
    assert_eq!(latest["working"]["lastSavedWithVersion"], "26.12.4");
    assert_eq!(fs::read(v0).unwrap(), original);
}

#[test]
fn creation_is_name_only_revocable_and_shares_the_template_namespace() {
    let mut c = fresh();
    let action = CreateBlankCase { name: "A".into() };
    let mut wire = serde_json::to_value(&action).unwrap();
    assert_eq!(
        wire,
        json!({"command": "create_blank_case", "payload": {"name": "A"}})
    );
    wire["payload"]["path"] = json!("arbitrary.rfproj.json");
    assert!(serde_json::from_value::<Command>(wire).is_err());
    c.ok(CreateBlankCase {
        name: "../A".into(),
    });
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.name"
    );
    c.ok(action);
    c.reattach();
    c.finish(Outcome::Cancelled);
    c.list();
    assert!(c.library_view().entries.is_empty());
    c.create("A");
    assert!(!c.library_view().active.as_ref().unwrap().authoring);
    let template = index(&c.root, &c.library_view().active.as_ref().unwrap().case_id);
    let original = fs::read(&template).unwrap();
    let save_id = c.view.controls.save_id.clone().unwrap();
    let candidate_id = c.candidate();
    c.ok(CloseCase);
    c.ok(CreateBlankCase { name: " a ".into() });
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.duplicate"
    );
    c.create_blank("B");
    c.reject(ConfirmPackage { candidate_id });
    c.reject(SaveCopy { save_id });
    c.check_authoring();
    c.ok(CloseCase);
    c.ok(CreateCase { name: " b ".into() });
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.duplicate"
    );
    c.list();
    assert_eq!(c.library_view().entries.len(), 2);
    let old = c
        .library_view()
        .entries
        .iter()
        .find(|e| !e.authoring)
        .unwrap();
    assert_eq!(old.name, "A");
    c.ok(open(old));
    c.finish(Outcome::Accepted);
    assert!(c.library_view().history.is_some());
    assert!(c.view.controls.can_select_package);
    assert_eq!(fs::read(template).unwrap(), original);
}

#[test]
fn working_save_does_not_grant_version_delivery_package_confirmation_or_run_actions() {
    let mut c = fresh();
    let path = c.create_blank("只建模");
    let original = fs::read(&path).unwrap();
    let active = c.library_view().active.clone().unwrap();
    let export = PreviewExport {
        case_id: active.case_id,
        preview_id: active.preview_id.unwrap(),
    };
    c.reject(export);
    c.add_unit(BuiltinUnitKind::Feed);
    let save_id = c.view.controls.save_id.clone().unwrap();
    let snapshot_id = json(&path)["working"]["baseSnapshotId"]
        .as_str()
        .unwrap()
        .to_owned();
    for action in [
        ConfirmPackage {
            candidate_id: save_id.clone(),
        },
        ConfirmComponents {
            candidate_id: save_id.clone(),
            component_ids: vec![],
        },
        ResumeAuto,
        SaveVersion {
            save_id: save_id.clone(),
            name: "不可用".into(),
            note: String::new(),
        },
        ContinueVersion {
            save_id: save_id.clone(),
            snapshot_id,
            choice: BranchChoice::Discard,
        },
    ] {
        c.reject(action);
        c.check_authoring();
    }
    assert!(c.w.take_picker().is_none());
    c.add_unit(BuiltinUnitKind::Valve);
    c.reject(SaveCopy { save_id });
    let graph = c.view.graph.clone();
    c.leave(CloseChoice::Return);
    assert_eq!(c.view.graph, graph);
    assert!(c.view.controls.dirty);
    c.leave(CloseChoice::Discard);
    c.list();
    let listed = c.library_view().entries[0].clone();
    let case_id = listed.case_id;
    let preview_id = listed.preview_id.unwrap();
    c.reject(PreviewExport {
        case_id: case_id.clone(),
        preview_id: preview_id.clone(),
    });
    c.reject(PreviewFork {
        case_id,
        preview_id,
    });
    assert!(c.library_view().fork.is_none() && c.library_view().delivery.is_none());
    assert!(c.w.take_picker().is_none());
    assert_eq!(fs::read(path).unwrap(), original);
    c.open_entry();
    c.check_authoring();
    assert!(c.view.graph.as_ref().unwrap().units.is_empty());
}

#[test]
fn changed_generation_blocks_stale_open_and_save_on_close_keeps_the_dirty_session() {
    let mut first = fresh();
    let path = first.create_blank("并发");
    let mut second = Client::library(first.root.clone(), "26.12.4");
    second.open_entry();
    let mut stale_list = Client::library(first.root.clone(), "26.12.2");
    first.add_unit(BuiltinUnitKind::Valve);
    first.save_managed();
    let current = fs::read(&path).unwrap();
    stale_list.ok(open(&stale_list.library_view().entries[0]));
    assert_eq!(
        stale_list.finish(Outcome::Rejected).unwrap().code,
        "studio.case.changed"
    );
    assert!(stale_list.view.graph.is_none());
    second.add_unit(BuiltinUnitKind::Heater);
    let graph = second.view.graph.clone();
    second.leave(CloseChoice::Save);
    assert_eq!(
        second.finish(Outcome::Rejected).unwrap().code,
        "studio.case.changed"
    );
    assert!(second.view.controls.dirty && second.view.close.is_none());
    assert_eq!(second.view.graph, graph);
    assert_eq!(fs::read(&path).unwrap(), current);
}

#[test]
fn modified_working_file_is_not_overwritten_by_the_next_save() {
    let mut c = fresh();
    let path = c.create_blank("外改");
    c.add_unit(BuiltinUnitKind::Valve);
    c.save_managed();
    let current = fs::read(&path).unwrap();
    let digest = c.view.controls.saved_sha256.as_ref().unwrap();
    let body = path.with_file_name(format!("work-{digest}.rfproj.json"));
    let mut external = fs::read(&body).unwrap();
    external.push(b' ');
    fs::write(&body, &external).unwrap();
    c.add_unit(BuiltinUnitKind::Heater);
    let graph = c.view.graph.clone();
    c.ok(SaveCopy {
        save_id: c.view.controls.save_id.clone().unwrap(),
    });
    c.finish(Outcome::Rejected).unwrap();
    assert!(c.view.controls.dirty);
    assert_eq!(c.view.graph, graph);
    assert_eq!(fs::read(&path).unwrap(), current);
    assert_eq!(fs::read(&body).unwrap(), external);
}

// A newly placed heater has no specification. Seed a supported duty through
// the shared editor, then reopen it at the wire boundary.
pub(super) fn reopened_heater() -> Client {
    let mut c = fresh();
    c.create_blank("负荷");
    c.place(PlacementKind::Heater, 10., 20.);
    let p = c.w.project.as_mut().unwrap();
    let w = &p.app.workspace;
    let unit = w.document.flowsheet.units.keys().next().unwrap().clone();
    let at = w.document.metadata.updated_at + Duration::from_secs(1);
    assert!(
        p.app
            .apply_pr76_specification(
                &w.project_departure_checkpoint(),
                &unit,
                rf_ui::pr76_edit::Specification::Heater {
                    outlet_temperature_k: None,
                    heat_duty_w: Some(19_000.),
                    outlet_pressure_pa: None,
                },
                at,
            )
            .unwrap()
    );
    p.changed();
    c.ok(GetSnapshot);
    c.save_managed();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    c
}

#[test]
fn reopened_half_graph_edits_and_saves_a_heater_spec_without_starting_a_run() {
    let mut c = reopened_heater();
    let heater = c.model().units[0].id.clone();
    c.enter_kw(&heater, "23");
    c.check_authoring();
    assert_eq!(
        c.view.graph.as_ref().unwrap().units[0].heat_duty_w,
        Some(23_000.)
    );
    c.save_managed();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    c.check_authoring();
    assert_eq!(
        c.view.graph.as_ref().unwrap().units[0].heat_duty_w,
        Some(23_000.)
    );
    assert_eq!(c.library_view().active.as_ref().unwrap().generation, 2);
}
