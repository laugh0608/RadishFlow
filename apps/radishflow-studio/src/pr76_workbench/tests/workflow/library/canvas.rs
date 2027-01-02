//! Use the public commands all the way from blank creation to cold reopen.
//! No graph mutation or fabricated layout authority in these tests.
use super::*;
use PlacementKind::{Feed, FlashDrum, Heater, Valve};

impl Client {
    pub(super) fn layout(&self) -> &CanvasLayout {
        self.view.controls.layout.as_ref().unwrap()
    }

    fn placement(&self, kind: PlacementKind, x: f64, y: f64) -> Command {
        PlaceUnit {
            kind,
            place_id: self.layout().place_id.clone().unwrap(),
            x,
            y,
        }
    }

    pub(super) fn movement(&self, unit_id: &str, x: f64, y: f64) -> Command {
        MoveUnit {
            edit_id: self.layout().edit_id.clone().unwrap(),
            unit_id: unit_id.into(),
            x,
            y,
        }
    }

    pub(super) fn camera(&self, viewport: Option<CanvasViewport>) -> Command {
        SetViewport {
            edit_id: self.layout().edit_id.clone().unwrap(),
            viewport,
        }
    }

    pub(super) fn place(&mut self, kind: PlacementKind, x: f64, y: f64) -> String {
        let previous = self.view.graph.clone().unwrap();
        let action = self.placement(kind, x, y);
        self.ok(action);
        let graph = self.view.graph.as_ref().unwrap();
        assert_eq!(graph.revision, previous.revision + 1);
        assert_eq!(graph.units.len(), previous.units.len() + 1);
        assert_eq!(graph.streams, previous.streams);
        let unit = graph
            .units
            .iter()
            .find(|u| !previous.units.iter().any(|v| u.id == v.id))
            .unwrap();
        assert_eq!(
            unit.ports.len(),
            match kind {
                Feed => 1,
                Heater | Valve => 2,
                FlashDrum => 3,
            }
        );
        assert!(unit.ports.iter().all(|p| p.stream_id.is_none()));
        assert!(self.view.controls.dirty && self.layout().dirty);
        assert!(self.view.result.is_none() && self.view.controls.run_id.is_none());
        assert_eq!(graph.units.len(), self.layout().positions.len());
        let id = unit.id.clone();
        assert!(self.layout().positions.contains(&UnitPosition {
            unit_id: id.clone(),
            x,
            y
        }));
        id
    }
}

fn manual() -> Option<CanvasViewport> {
    Some(CanvasViewport {
        x: -280.125,
        y: 410.75,
        zoom: 1.625,
    })
}

fn sidecar(path: &Path) -> PathBuf {
    let saved = json(path);
    let head = &saved["working"];
    path.with_file_name(format!(
        "layout-{}-{}.json",
        head["generation"],
        head["sha256"].as_str().unwrap()
    ))
}

#[test]
fn placements_and_camera_roundtrip_without_touching_v0_or_starting_a_job() {
    let mut c = fresh();
    let path = c.create_blank("布局");
    let v0 = path.with_file_name("v0.rfproj.json");
    let initial = fs::read(&v0).unwrap();
    let first = c.place(Feed, -551.25, 412.);
    let other = c.place(Feed, -554., -111.);
    assert_ne!(first, other);
    c.place(Heater, 100., 402.);
    c.place(Valve, 765., 407.);
    c.place(FlashDrum, 2025., -1408.);
    let graph = c.view.graph.clone();
    let history = c.view.controls.history_id.clone();
    let old = c.view.controls.save_id.clone().unwrap();
    c.ok(c.movement(&first, -701., -22.75));
    c.ok(c.camera(manual()));
    let positions = c.layout().positions.clone();
    assert_eq!(c.view.graph, graph);
    assert_eq!(c.view.controls.history_id, history);
    c.reject(SaveCopy { save_id: old });
    c.save_managed();
    assert!(!c.layout().dirty);
    let layout = json(&sidecar(&path));
    assert_eq!(layout["positions"][&first]["y"], -22.75);
    assert_eq!(layout["positions"][&other]["x"], -554.);
    assert_eq!(layout["positions"].as_object().unwrap().len(), 5);
    assert_eq!(layout["viewport"]["zoom"], 1.625);
    let manifest = json(&path);
    assert!(manifest.get("layout").is_none());
    assert_eq!(manifest["schemaVersion"], 5);
    let work = path.with_file_name(format!(
        "work-{}.rfproj.json",
        manifest["working"]["sha256"].as_str().unwrap()
    ));
    assert_eq!(json(&work)["schemaVersion"], 4);
    let original = fs::read(&work).unwrap();
    let saved = fs::read(&path).unwrap();
    let root = c.root.clone();
    c.ok(CloseCase);
    drop(c);
    let mut c = Client::library(root, "27.1.2");
    c.open_entry();
    assert_eq!(c.view.graph, graph);
    assert_eq!(c.layout().positions, positions);
    assert_eq!(c.layout().viewport, manual());
    assert!(c.layout().warning.is_none());
    assert!(c.view.controls.save_id.is_none());
    c.ok(c.movement(&first, -3000., 77.));
    c.ok(c.camera(None));
    assert!(c.layout().dirty && !c.view.controls.dirty);
    assert!(c.view.controls.history_id.is_none());
    let entry = c.library_view().active.clone();
    c.save_managed();
    assert!(!c.layout().dirty);
    assert_eq!(c.library_view().active, entry);
    assert_eq!(fs::read(&work).unwrap(), original);
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(fs::read(&v0).unwrap(), initial);
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert_eq!(c.view.graph, graph);
    assert!(c.layout().positions.contains(&UnitPosition {
        unit_id: first,
        x: -3000.,
        y: 77.
    }));
    assert_eq!(c.layout().viewport, None);
    assert!(c.view.controls.reviewing_saved && c.view.result.is_none());
}

#[test]
fn placement_undo_prunes_only_its_symbol_and_new_branches_cannot_borrow_positions() {
    let mut c = fresh();
    let path = c.create_blank("撤销");
    let keep = c.place(Valve, 2., 3.);
    let removed = c.place(Valve, 88., 125.);
    let history_id = c.view.controls.history_id.clone().unwrap();
    c.ok(c.movement(&keep, -560., 360.));
    c.ok(c.movement(&removed, 998., -42.));
    let stale_drag = c.movement(&removed, 888., 111.);
    c.ok(Undo { history_id });
    c.reject(stale_drag);
    assert_eq!(
        c.layout().positions,
        [UnitPosition {
            unit_id: keep,
            x: -560.,
            y: 360.
        }]
    );
    assert_eq!(c.view.graph.as_ref().unwrap().units.len(), 1);
    let next = c.place(Valve, 0., 34.);
    assert_ne!(next, removed);
    c.save_managed();
    assert!(json(&sidecar(&path))["positions"].get(&removed).is_none());
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    c.place(Valve, 127., -688.);
    assert!(!c.layout().positions.iter().any(|p| p.x == 998.));
}

#[test]
fn layout_only_departure_can_return_discard_or_save_without_advancing_the_project() {
    let mut c = fresh();
    let path = c.create_blank("布局离开保护");
    let id = c.place(Feed, 10., -5.);
    c.save_managed();
    let file = sidecar(&path);
    let before = fs::read(&file).unwrap();
    let saved = fs::read(&path).unwrap();
    c.ok(c.movement(&id, 11., 7.));
    c.ok(c.movement(&id, 10., -5.));
    assert!(!c.layout().dirty && c.view.controls.save_id.is_none());
    c.ok(c.camera(manual()));
    c.leave(CloseChoice::Return);
    assert_eq!(c.layout().viewport, manual());
    c.leave(CloseChoice::Discard);
    c.list();
    c.open_entry();
    assert!(c.layout().viewport.is_none());
    c.place(Valve, 999., 888.);
    c.ok(c.movement(&id, -1., -2.));
    c.leave(CloseChoice::Discard);
    assert_eq!(fs::read(&file).unwrap(), before);
    c.list();
    c.open_entry();
    assert_eq!(c.layout().positions.len(), 1);
    c.ok(c.camera(manual()));
    c.leave(CloseChoice::Save);
    assert_eq!(c.view.controls.phase, Phase::Saving);
    c.reattach();
    c.finish(Outcome::Accepted);
    assert!(c.view.graph.is_none());
    assert_eq!(fs::read(&path).unwrap(), saved);
    c.list();
    c.open_entry();
    assert_eq!(c.layout().viewport, manual());
    assert_eq!(c.layout().positions[0].x, 10.);
}

#[test]
fn tokens_cannot_be_replayed_after_drag_reload_save_undo_or_case_change() {
    let mut c = fresh();
    c.create_blank("权限");
    let request = c.placement(Valve, 3., 7.);
    let unit = c.place(Valve, 3., 7.);
    let old_place = c.placement(FlashDrum, 37., 42.);
    let old_drag = c.movement(&unit, 2., -2.);
    let old_camera = c.camera(manual());
    c.reject(request);
    c.ok(old_drag.clone());
    let after = c.view.clone();
    c.reject(old_place);
    c.reject(old_camera);
    c.reject(old_drag);
    assert_eq!(c.view, after);
    let old_drag = c.movement(&unit, 888., 222.);
    c.reattach();
    c.reject(old_drag);
    let stale = c.placement(Heater, 0., 0.);
    let stale_move = c.movement(&unit, 999., 999.);
    c.ok(SaveCopy {
        save_id: c.view.controls.save_id.clone().unwrap(),
    });
    assert!(c.layout().edit_id.is_none() && c.layout().place_id.is_none());
    c.reject(stale.clone());
    c.finish(Outcome::Accepted);
    c.reject(stale);
    c.reject(stale_move);
    let place = c.placement(Valve, 99., 33.);
    let old_camera = c.camera(manual());
    c.ok(CloseCase);
    c.create("示例");
    assert!(c.view.controls.layout.is_none());
    let sample = c.view.clone();
    c.reject(place);
    c.reject(old_camera);
    assert_eq!(c.view, sample);
    c.ok(CloseCase);
    c.list();
    let blank = c
        .library_view()
        .entries
        .iter()
        .find(|e| e.authoring)
        .unwrap();
    c.ok(open(blank));
    c.finish(Outcome::Accepted);
    assert_eq!(c.layout().positions.len(), 1);
    assert_eq!(c.layout().positions[0].x, 2.);
    assert!(c.layout().viewport.is_none());
}

#[test]
fn invalid_geometry_and_unknown_targets_cannot_change_placement_history() {
    let mut c = fresh();
    c.create_blank("无效坐标");
    let id = c.place(FlashDrum, -300., 170.);
    let before = c.view.clone();
    for action in [
        c.placement(Feed, 1_000_001., 1.),
        c.movement(&id, 0., -1_000_001.),
        c.movement("missing", 15., 64.),
        c.camera(Some(CanvasViewport {
            x: -1_000_001.,
            y: 0.,
            zoom: 1.,
        })),
        c.camera(Some(CanvasViewport {
            x: 0.,
            y: 0.,
            zoom: 0.,
        })),
        c.camera(Some(CanvasViewport {
            x: 0.,
            y: 0.,
            zoom: 3.01,
        })),
        MoveUnit {
            edit_id: c.layout().place_id.clone().unwrap(),
            unit_id: id.clone(),
            x: 3.,
            y: 6.,
        },
        PlaceUnit {
            place_id: c.layout().edit_id.clone().unwrap(),
            kind: Feed,
            x: 4.,
            y: 5.,
        },
    ] {
        c.reject(action);
        assert_eq!(c.view, before);
    }
    c.ok(Undo {
        history_id: before.controls.history_id.unwrap(),
    });
    assert!(c.layout().positions.is_empty());
    assert!(c.view.graph.as_ref().unwrap().units.is_empty());
}

#[test]
fn concurrent_layout_save_cannot_overwrite_the_winner_or_complete_a_stale_close() {
    let mut c = fresh();
    let path = c.create_blank("冲突");
    let id = c.place(Heater, -30., -45.);
    c.save_managed();
    let mut other = Client::library(c.root.clone(), "1.0");
    other.open_entry();
    c.ok(c.movement(&id, -100., 0.));
    other.ok(other.movement(&id, 240., 50.));
    other.save_managed();
    let file = sidecar(&path);
    let published = fs::read(&file).unwrap();
    c.leave(CloseChoice::Save);
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.layout_changed"
    );
    assert_eq!(c.layout().positions[0].x, -100.);
    assert!(c.layout().dirty && !c.view.controls.dirty);
    assert_eq!(fs::read(file).unwrap(), published);
    assert!(c.view.controls.save_id.is_some());
    c.leave(CloseChoice::Discard);
    c.list();
    c.open_entry();
    assert_eq!(c.layout().positions[0].x, 240.);
}

#[test]
fn pending_heater_draft_survives_geometry_but_revokes_placement() {
    let mut c = authoring::reopened_heater();
    let unit = c.layout().positions[0].unit_id.clone();
    let old = c.placement(Valve, 240., 0.);
    c.replace_equipment(&unit, EquipmentTarget::Duty, "21");
    let draft = c.device_draft(&unit).clone();
    let before = c.view.graph.clone();
    assert!(c.layout().place_id.is_none());
    assert_eq!(c.reject(old.clone()), busy().code);
    c.ok(c.movement(&unit, -45., 33.));
    c.ok(c.camera(manual()));
    assert_eq!(c.device_draft(&unit), &draft);
    assert_eq!(c.view.graph, before);
    assert!(c.layout().place_id.is_none());
    c.ok(DiscardDraft {
        draft_id: draft.draft_id,
    });
    c.reject(old);
    c.place(Valve, 240., 0.);
    assert_eq!(c.layout().viewport, manual());
    assert!(
        c.layout()
            .positions
            .iter()
            .any(|p| p.unit_id == unit && p.x == -45.)
    );
}
