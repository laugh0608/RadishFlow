//! Transaction tests use the serialized Tauri boundary, including cold opens.
//! A preview does not reserve the stream or alter either history.
use super::*;
use PlacementKind::{Feed as Source, FlashDrum, Heater, Valve};
use TopologyEdit::*;
use TopologyEnd::{Both, Sink};

pub(super) fn port(unit: &str, name: &str) -> TopologyPort {
    TopologyPort {
        unit_id: unit.into(),
        port: name.into(),
    }
}

fn inlet(unit: &str) -> Option<TopologyPort> {
    Some(port(unit, "inlet"))
}

pub(super) fn wire(from: &str, to: &str) -> TopologyEdit {
    Connect {
        source: port(from, "outlet"),
        sink: inlet(to),
    }
}

pub(super) fn bind(id: &str, from: &str, to: &str) -> TopologyEdit {
    Bind {
        stream_id: id.into(),
        source: port(from, "outlet"),
        sink: inlet(to),
    }
}

pub(super) fn disconnect(id: &str, end: TopologyEnd) -> TopologyEdit {
    Disconnect {
        stream_id: id.into(),
        end,
    }
}

impl Client {
    fn topology(&self) -> &TopologyView {
        self.view.controls.topology.as_ref().unwrap()
    }

    pub(super) fn prepare_edit(&self, edit: TopologyEdit) -> Command {
        PreviewTopology {
            edit_id: self.topology().edit_id.clone().unwrap(),
            edit,
        }
    }

    fn preview_edit(&mut self, edit: TopologyEdit) -> TopologyPreview {
        let before = self.view.clone();
        self.ok(self.prepare_edit(edit.clone()));
        assert_eq!(self.view.graph, before.graph);
        assert_eq!(self.view.drafts, before.drafts);
        assert_eq!(self.view.controls.dirty, before.controls.dirty);
        assert_eq!(self.layout().dirty, before.controls.layout.unwrap().dirty);
        assert!(self.layout().edit_id.is_none() && self.layout().place_id.is_none());
        assert!(self.view.controls.save_id.is_none() && self.view.controls.history_id.is_none());
        assert!(self.topology().edit_id.is_none() && self.topology().redo_id.is_none());
        let preview = self.topology().preview.clone().unwrap();
        assert_eq!(preview.edit, edit);
        assert!(!preview.summary.is_empty() && !preview.impact.is_empty());
        preview
    }

    pub(super) fn commit_edit(&mut self, edit: TopologyEdit) -> TopologyPreview {
        let preview = self.preview_edit(edit);
        let cursor = self
            .w
            .project
            .as_ref()
            .unwrap()
            .app
            .workspace
            .command_history
            .cursor;
        let revision = self.model().revision;
        self.ok(ConfirmTopology {
            preview_id: preview.preview_id.clone(),
        });
        assert_eq!(
            self.w
                .project
                .as_ref()
                .unwrap()
                .app
                .workspace
                .command_history
                .cursor,
            cursor + 1
        );
        assert_eq!(self.model().revision, revision + 1);
        assert!(self.topology().preview.is_none() && self.topology().edit_id.is_some());
        assert!(self.view.controls.history_id.is_some() && self.topology().redo_id.is_none());
        assert_eq!(self.view.controls.phase, Phase::Idle);
        assert!(self.view.controls.run_id.is_none() && self.view.result.is_none());
        preview
    }

    pub(super) fn model(&self) -> &GraphView {
        self.view.graph.as_ref().unwrap()
    }

    pub(super) fn bound(&self, unit: &str, name: &str) -> Option<&str> {
        self.model()
            .units
            .iter()
            .find(|u| u.id == unit)
            .unwrap()
            .ports
            .iter()
            .find(|p| p.name == name)
            .unwrap()
            .stream_id
            .as_deref()
    }

    pub(super) fn back(&mut self) {
        self.ok(Undo {
            history_id: self.view.controls.history_id.clone().unwrap(),
        });
    }

    pub(super) fn forward(&mut self) {
        self.ok(Redo {
            redo_id: self.topology().redo_id.clone().unwrap(),
        });
    }

    fn move_symbol(&mut self, id: &str, x: f64) {
        self.ok(self.movement(id, x, 15.));
    }

    pub(super) fn symbol_x(&self, id: &str) -> f64 {
        self.layout()
            .positions
            .iter()
            .find(|p| p.unit_id == id)
            .unwrap()
            .x
    }
}

#[test]
fn from_half_graph_to_two_exports_across_cold_opens_preserves_v0_and_coordinates() {
    let mut c = fresh();
    let path = c.create_blank("接线");
    let v0 = path.with_file_name("v0.rfproj.json");
    let bytes = fs::read(&v0).unwrap();
    let feed = c.place(Source, -100., 5.);
    let heat = c.place(Heater, 125., 5.);
    let valve = c.place(Valve, 390., 5.);
    let flash = c.place(FlashDrum, 670., 5.);
    c.save_managed();
    let positions = c.layout().positions.clone();
    let first = c.commit_edit(wire(&feed, &heat)).stream_id.unwrap();
    c.commit_edit(wire(&heat, &valve));
    assert!(!c.layout().dirty && c.view.controls.dirty);
    assert_eq!(c.bound(&feed, "outlet"), Some(first.as_str()));
    assert_eq!(c.bound(&heat, "inlet"), Some(first.as_str()));
    assert!(c.model().streams.iter().all(|s| s.feed.is_none()));
    assert!(c.view.drafts.iter().all(|d| d.feed.is_none()));
    c.save_managed();
    let partial = c.model().clone();
    let root = c.root.clone();
    c.ok(CloseCase);
    drop(c);
    let mut c = Client::library(root, "1.0");
    c.open_entry();
    assert_eq!(&partial, c.model());
    assert!(c.topology().redo_id.is_none());
    c.commit_edit(wire(&valve, &flash));
    for end in ["liquid", "vapor"] {
        let external = Connect {
            source: port(&flash, end),
            sink: None,
        };
        let stream = c.commit_edit(external).stream_id.unwrap();
        assert_eq!(c.bound(&flash, end), Some(stream.as_str()));
    }
    assert_eq!(c.model().streams.len(), 5);
    assert_eq!(c.model().units.len(), 4);
    assert_ne!(c.bound(&flash, "liquid"), c.bound(&flash, "vapor"));
    let graph = c.model().clone();
    c.save_managed();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert_eq!(&graph, c.model());
    assert_eq!(positions, c.layout().positions);
    assert_eq!(json(&path)["working"]["generation"], 3);
    assert_eq!(json(&path)["schemaVersion"], 5);
    assert_eq!(fs::read(v0).unwrap(), bytes);
    assert!(c.view.controls.can_select_package && !c.view.controls.can_resume);
}

#[test]
fn unbound_half_bound_and_rewired_streams_keep_identity_and_one_history_entry() {
    let mut c = fresh();
    c.create_blank("改接");
    let a = c.place(Source, -150., 55.);
    let b = c.place(Source, -150., 300.);
    let x = c.place(Heater, 10., 140.);
    let y = c.place(Valve, 70., 240.);
    let id = c.commit_edit(wire(&a, &x)).stream_id.unwrap();
    let stream = Some(id.as_str());
    c.commit_edit(bind(&id, &a, &y));
    assert_eq!(c.bound(&x, "inlet"), None);
    c.back();
    assert_eq!(c.bound(&x, "inlet"), stream);
    assert_eq!(c.bound(&y, "inlet"), None);
    c.forward();
    assert_eq!(c.bound(&y, "inlet"), stream);
    let preview = c.commit_edit(bind(&id, &b, &y));
    assert!(preview.impact.iter().any(|s| s.contains("核对进料")));
    assert_eq!(c.bound(&a, "outlet"), None);
    assert_eq!(c.bound(&b, "outlet"), stream);
    c.commit_edit(disconnect(&id, TopologyEnd::Source));
    assert_eq!(c.bound(&y, "inlet"), stream);
    c.commit_edit(bind(&id, &a, &y));
    c.commit_edit(disconnect(&id, Sink));
    assert_eq!(c.bound(&a, "outlet"), stream);
    c.commit_edit(disconnect(&id, Both));
    c.save_managed();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert_eq!(c.model().streams[0].id, id);
    assert!(
        c.model()
            .units
            .iter()
            .flat_map(|u| &u.ports)
            .all(|p| p.stream_id.is_none())
    );
    c.commit_edit(bind(&id, &b, &x));
    c.commit_edit(DeleteStream {
        stream_id: id.clone(),
    });
    assert!(c.model().streams.is_empty());
    assert_eq!(c.model().units.len(), 4);
    c.back();
    assert_eq!(c.bound(&b, "outlet"), stream);
    assert_eq!(c.bound(&x, "inlet"), stream);
    c.forward();
    assert!(c.model().streams.is_empty());
}

#[test]
fn deleting_heater_replays_plan_and_endpoints_without_rewinding_other_layout_changes() {
    let mut c = authoring::reopened_heater();
    let heat = c.model().units[0].id.clone();
    let source = c.place(Source, -640., 15.);
    let valve = c.place(Valve, 240., 15.);
    let input = c.commit_edit(wire(&source, &heat)).stream_id.unwrap();
    let output = c.commit_edit(wire(&heat, &valve)).stream_id.unwrap();
    c.move_symbol(&heat, -35.);
    c.save_managed();
    let draft = c.device_draft(&heat).draft_id.clone();
    let preview = c.commit_edit(DeleteUnit {
        unit_id: heat.clone(),
    });
    for item in ["19000 W", &input, &output] {
        assert!(preview.impact.iter().any(|s| s.contains(item)));
    }
    assert_eq!(c.model().units.len(), 2);
    assert_eq!(c.model().streams.len(), 2);
    assert_eq!(c.bound(&source, "outlet"), Some(input.as_str()));
    assert_eq!(c.bound(&valve, "inlet"), Some(output.as_str()));
    assert!(!c.layout().positions.iter().any(|p| p.unit_id == heat));
    c.move_symbol(&source, -800.);
    let camera = Some(CanvasViewport {
        x: 133.,
        y: -40.,
        zoom: 1.2,
    });
    c.ok(c.camera(camera));
    c.back();
    assert_eq!(c.symbol_x(&heat), -35.);
    assert_eq!(c.symbol_x(&source), -800.);
    assert_eq!(c.layout().viewport, camera);
    assert_eq!(c.bound(&heat, "inlet"), Some(input.as_str()));
    assert_eq!(c.bound(&heat, "outlet"), Some(output.as_str()));
    assert_ne!(c.device_draft(&heat).draft_id, draft);
    c.reject(UpdateDraft {
        field: Heat,
        draft_id: draft.clone(),
        text: "99".into(),
    });
    c.reject(EditEquipment {
        unit_id: heat.clone(),
        draft_id: draft,
        edit: EquipmentEdit::Mode {
            mode: EquipmentMode::Temperature,
        },
    });
    c.move_symbol(&heat, -52.);
    c.forward();
    assert!(c.model().units.iter().all(|u| u.id != heat));
    c.save_managed();
    c.back();
    assert_eq!(c.symbol_x(&heat), -52.);
    let heater = c.model().units.iter().find(|u| u.id == heat).unwrap();
    assert_eq!(heater.heat_duty_w, Some(19_000.));
    assert_eq!(c.layout().viewport, camera);
    let retry = c.topology().redo_id.clone().unwrap();
    c.enter_kw(&heat, "32");
    assert!(c.topology().redo_id.is_none());
    c.reject(Redo { redo_id: retry });
    c.back();
    assert_eq!(
        c.model()
            .units
            .iter()
            .find(|u| u.id == heat)
            .unwrap()
            .heat_duty_w,
        Some(19_000.)
    );
    c.forward();
    assert_eq!(
        c.model()
            .units
            .iter()
            .find(|u| u.id == heat)
            .unwrap()
            .heat_duty_w,
        Some(32_000.)
    );
    assert_eq!(c.symbol_x(&heat), -52.);
}

#[test]
fn placement_and_deletion_share_history_across_layout_only_save_and_new_branch() {
    let mut c = fresh();
    c.create_blank("联合历史");
    let a = c.place(Valve, -250., 15.);
    let b = c.place(Valve, 180., 15.);
    c.move_symbol(&b, 209.);
    c.back();
    c.move_symbol(&a, -112.);
    c.forward();
    assert_eq!(c.symbol_x(&b), 209.);
    c.save_managed();
    let saved_revision = c.model().revision;
    c.commit_edit(DeleteUnit { unit_id: b.clone() });
    c.back();
    // Replay restores the drawing but advances the document revision. Save
    // that revision first so the following drag really is layout-only.
    assert_eq!(c.model().revision, saved_revision + 2);
    assert!(c.view.controls.dirty && !c.layout().dirty);
    assert_eq!(c.symbol_x(&b), 209.);
    c.save_managed();
    assert!(!c.view.controls.dirty && !c.layout().dirty);
    let saved = c.library_view().active.clone();
    c.move_symbol(&b, 44.);
    assert!(!c.view.controls.dirty && c.layout().dirty);
    let old = c.topology().redo_id.clone().unwrap();
    c.save_managed();
    assert_eq!(c.library_view().active, saved);
    c.reject(Redo { redo_id: old });
    c.forward();
    c.back();
    assert_eq!(c.symbol_x(&a), -112.);
    assert_eq!(c.symbol_x(&b), 44.);
    assert!(!c.layout().dirty);
    let superseded = c.topology().redo_id.clone().unwrap();
    let d = c.place(Valve, 650., 380.);
    c.reject(Redo {
        redo_id: superseded,
    });
    c.back();
    c.forward();
    assert_eq!(c.symbol_x(&d), 650.);
    assert_eq!(c.symbol_x(&b), 44.);
    c.save_managed();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert!(c.topology().redo_id.is_none() && c.view.controls.history_id.is_none());
}

#[test]
fn preview_is_exclusive_revocable_and_does_not_reserve_a_stream_or_truncate_redo() {
    let mut c = fresh();
    c.create_blank("确认与撤销");
    let a = c.place(Source, -260., 0.);
    let b = c.place(Valve, 160., 0.);
    c.place(Valve, 780., 0.);
    c.back();
    let previous = c.topology().redo_id.clone().unwrap();
    let drag = c.movement(&a, 10., 15.);
    let undo = Undo {
        history_id: c.view.controls.history_id.clone().unwrap(),
    };
    let save = SaveCopy {
        save_id: c.view.controls.save_id.clone().unwrap(),
    };
    let edit = wire(&a, &b);
    let old = c.prepare_edit(edit.clone());
    let preview = c.preview_edit(edit.clone());
    let commit = ConfirmTopology {
        preview_id: preview.preview_id.clone(),
    };
    let review = c.view.clone();
    for action in [
        drag,
        save,
        undo,
        old.clone(),
        Redo { redo_id: previous },
        ConfirmTopology {
            preview_id: "wrong".into(),
        },
    ] {
        c.reject(action);
        assert_eq!(c.view, review);
    }
    c.ok(CancelTopology {
        preview_id: preview.preview_id,
    });
    c.reject(commit);
    c.reject(old);
    assert!(c.topology().redo_id.is_some());
    let retry = c.preview_edit(edit.clone());
    assert_eq!(preview.stream_id, retry.stream_id);
    c.reattach();
    assert!(c.topology().preview.is_none());
    c.reject(ConfirmTopology {
        preview_id: retry.preview_id,
    });
    let third = c.preview_edit(edit.clone());
    c.leave(CloseChoice::Return);
    assert!(c.topology().preview.is_none());
    c.reject(ConfirmTopology {
        preview_id: third.preview_id,
    });
    let done = c.commit_edit(edit);
    assert_eq!(done.stream_id, preview.stream_id);
    c.reject(ConfirmTopology {
        preview_id: done.preview_id,
    });
    assert_eq!(c.model().streams.len(), 1);
}

#[test]
fn invalid_endpoints_cycle_and_implicit_replacements_leave_graph_and_grants_intact() {
    let mut c = fresh();
    c.create_blank("无环");
    let a = c.place(Heater, 0., 0.);
    let b = c.place(Valve, 300., 0.);
    let other = c.place(Valve, 600., 0.);
    let source = c.place(Source, 900., 0.);
    let id = c.commit_edit(wire(&a, &b)).stream_id.unwrap();
    c.place(Heater, 1200., 0.);
    c.back();
    let before = c.view.clone();
    let history =
        c.w.project
            .as_ref()
            .unwrap()
            .app
            .workspace
            .command_history
            .clone();
    for (op, reason) in [
        (wire(&b, &a), "cycle"),
        (wire(&other, &other), "cycle"),
        (wire(&source, &b), "occupied"),
        (wire(&a, &other), "occupied"),
        (bind(&id, &source, &other), "two_ends"),
        (bind(&id, &a, &b), "unchanged"),
        (
            Bind {
                stream_id: id.clone(),
                source: port(&a, "outlet"),
                sink: None,
            },
            "disconnect_required",
        ),
        (
            Connect {
                source: port(&a, "inlet"),
                sink: None,
            },
            "direction",
        ),
        (
            Connect {
                source: port(&b, "invalid"),
                sink: None,
            },
            "port",
        ),
        (
            DeleteStream {
                stream_id: "unknown".into(),
            },
            "stale",
        ),
        (
            DeleteUnit {
                unit_id: id.clone(),
            },
            "stale",
        ),
    ] {
        let code = c.reject(c.prepare_edit(op));
        assert!(code.ends_with(reason), "{code} expected {reason}");
        assert_eq!(c.view, before);
        assert_eq!(
            c.w.project.as_ref().unwrap().app.workspace.command_history,
            history
        );
    }
    c.forward();
    assert_eq!(c.model().units.len(), 5);
}

#[test]
fn same_revision_plan_change_invalidates_consent_to_remove_a_heater() {
    let mut c = authoring::reopened_heater();
    let id = c.model().units[0].id.clone();
    let revision = c.model().revision;
    let preview = c.preview_edit(DeleteUnit { unit_id: id });
    assert!(preview.impact.iter().any(|s| s.contains("19000 W")));
    // Simulate a shared editor changing only the plan after review, without
    // the normal workbench notification that revokes outstanding grants.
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
                    heat_duty_w: Some(28_000.),
                    outlet_pressure_pa: None,
                },
                at,
            )
            .unwrap()
    );
    let confirm = ConfirmTopology {
        preview_id: preview.preview_id,
    };
    assert_eq!(c.reject(confirm.clone()), stale().code);
    c.reject(confirm);
    assert!(c.topology().preview.is_none());
    assert_eq!(c.model().revision, revision);
    assert_eq!(c.model().units[0].heat_duty_w, Some(28_000.));
    c.back();
    assert_eq!(c.model().units[0].heat_duty_w, Some(19_000.));
}

#[test]
fn pending_specification_and_sample_never_accept_topology_intent() {
    let mut c = authoring::reopened_heater();
    let id = c.model().units[0].id.clone();
    let old = c.prepare_edit(DeleteUnit {
        unit_id: id.clone(),
    });
    c.replace_equipment(&id, EquipmentTarget::Duty, "1e-");
    let draft = c.device_draft(&id).clone();
    assert!(c.topology().edit_id.is_none() && c.topology().redo_id.is_none());
    assert_eq!(c.reject(old.clone()), busy().code);
    c.move_symbol(&id, 23.);
    assert_eq!(c.device_draft(&id), &draft);
    c.ok(DiscardDraft {
        draft_id: draft.draft_id,
    });
    c.reject(old.clone());
    c.leave(CloseChoice::Discard);
    c.list();
    c.create("旧模板");
    assert!(c.view.controls.topology.is_none());
    let original = c.view.clone();
    c.reject(old);
    c.reject(Redo {
        redo_id: "1".into(),
    });
    assert_eq!(c.view, original);
}
