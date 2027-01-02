//! Selection and binding in an authoring case use host-owned bundled files.
//! Exercise the same wire boundary as the desktop, without a file picker.
use super::*;
use PlacementKind::{Feed as Source, Heater, Valve};
use topology::{bind, disconnect, port, wire};

mod feeds;
mod persistence;

const A: &str = "comp-a";
const B: &str = "comp-b";
const C: &str = "comp-c";
const D: &str = "comp-d";
const PACKAGE: &str = "synthetic-quaternary-v17";

fn select(candidate: &str, ids: &[&str]) -> Command {
    ConfirmComponents {
        candidate_id: candidate.into(),
        component_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
    }
}

impl Client {
    fn basis(&self) -> &BasisView {
        self.view.controls.basis.as_deref().unwrap()
    }

    pub(super) fn quiet_model(&self) {
        let controls = &self.view.controls;
        assert_eq!(controls.phase, Phase::Idle);
        let available = self.view.package.candidate.is_none() && self.basis().upgrade_id.is_none();
        let ready = controls.preflight.as_ref().unwrap().status == PreflightStatus::Ready;
        assert_eq!(
            controls.can_pause,
            available && controls.mode == RunMode::Auto
        );
        assert_eq!(
            controls.can_resume,
            available && ready && controls.mode == RunMode::Paused
        );
        assert!(controls.run_id.is_none() && self.view.result.is_none());
        assert!(self.library_view().history.is_none());
        assert!(self.w.worker.is_none());
    }

    fn begin_basis(&mut self) -> String {
        assert!(self.view.controls.can_select_package);
        let graph = self.model().clone();
        let bound = self.view.package.bound.clone();
        self.ok(SelectPackage);
        assert_eq!(self.view.controls.phase, Phase::Checking);
        assert!(self.w.take_picker().is_none());
        self.finish(Outcome::Accepted);
        self.quiet_model();
        assert_eq!(self.model(), &graph);
        assert_eq!(self.view.package.bound, bound);
        let pkg = self.view.package.candidate.as_ref().unwrap();
        assert_eq!(pkg.package_id, PACKAGE);
        assert_eq!(pkg.component_ids, [C, A, D, B]);
        let rows = &self.basis().components;
        assert_eq!(
            rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            [A, B, C, D]
        );
        assert_eq!(rows[0].name, "Light");
        assert_eq!(rows[2].name, "Heavy");
        self.view.package.candidate_id.clone().unwrap()
    }

    fn commit_basis(&mut self, id: &str, ids: &[&str]) {
        let mut sorted = ids.to_vec();
        sorted.sort_unstable();
        let revision = self.model().revision;
        let changed = self.model().property_package_id.is_none()
            || !self
                .model()
                .components
                .iter()
                .map(|x| x.id.as_str())
                .eq(sorted.iter().copied());
        self.ok(select(id, ids));
        assert_eq!(self.view.controls.phase, Phase::Confirming);
        assert_eq!(self.model().revision, revision);
        self.finish(Outcome::Accepted);
        self.quiet_model();
        assert!(self.view.package.candidate.is_none());
        assert_eq!(
            self.view.package.bound.as_ref().unwrap().package_id,
            PACKAGE
        );
        assert_eq!(self.model().property_package_id.as_deref(), Some(PACKAGE));
        assert_eq!(self.model().revision, revision + u64::from(changed));
        assert_eq!(
            self.model()
                .components
                .iter()
                .map(|x| x.id.as_str())
                .collect::<Vec<_>>(),
            sorted
        );
    }

    pub(super) fn select_basis(&mut self, ids: &[&str]) {
        let candidate = self.begin_basis();
        self.commit_basis(&candidate, ids);
    }

    fn upgrade_prompt(&mut self) -> String {
        let save_id = self.view.controls.save_id.clone().unwrap();
        self.ok(SaveCopy { save_id });
        self.quiet_model();
        assert!(self.view.controls.save_id.is_none());
        assert!(self.view.controls.history_id.is_none());
        assert!(self.layout().place_id.is_none());
        assert_eq!(self.basis().schema_version, 5);
        self.basis().upgrade_id.clone().unwrap()
    }

    pub(super) fn upgrade(&mut self) {
        let upgrade_id = self.upgrade_prompt();
        self.ok(ResolveUpgrade {
            upgrade_id,
            confirm: true,
        });
        assert_eq!(self.view.controls.phase, Phase::Saving);
        self.finish(Outcome::Accepted);
        assert_eq!(self.basis().schema_version, 6);
        assert!(self.basis().upgrade_id.is_none());
        assert!(!self.view.controls.dirty && !self.layout().dirty);
        self.quiet_model();
    }

    fn export_feed(&mut self, x: f64) -> (String, String) {
        let unit = self.place(Source, x, 15.);
        let stream = self
            .commit_edit(TopologyEdit::Connect {
                source: port(&unit, "outlet"),
                sink: None,
            })
            .stream_id
            .unwrap();
        (unit, stream)
    }
}

#[test]
fn package_only_single_component_subset_and_all_preserve_the_editor_boundary() {
    let mut c = fresh();
    c.create_blank("先选包");
    c.select_basis(&[]);
    let (feed, stream) = c.export_feed(35.);
    assert!(!c.draft(Feed).can_edit);
    assert!(c.model().streams[0].feed.is_none());
    for ids in [&[C][..], &[C, B], &[C, B, D], &[D, C, A, B]] {
        c.select_basis(ids);
        let form = c.draft(Feed).feed.as_ref().unwrap();
        assert_eq!((&form.unit_id, &form.stream_id), (&feed, &stream));
        assert!(form.temperature.text.is_empty());
        assert!(form.pressure.text.is_empty());
        assert!(form.flow.text.is_empty());
        assert_eq!(form.fractions.len(), ids.len());
        assert!(form.fractions.iter().all(|f| f.cell.text.is_empty()));
        assert!(c.model().streams[0].feed.is_none());
    }
    c.select_basis(&[]);
    assert!(!c.draft(Feed).can_edit);
    c.reject(ResumeAuto);
    c.quiet_model();
}

#[test]
fn candidate_is_exclusive_revocable_and_checks_the_explicit_set() {
    let mut c = fresh();
    c.create_blank("候选");
    let unit = c.place(Source, 0., 0.);
    let heater = c.place(Heater, 240., 0.);
    let wire = c.prepare_edit(wire(&unit, &heater));
    let save = SaveCopy {
        save_id: c.view.controls.save_id.clone().unwrap(),
    };
    let undo = Undo {
        history_id: c.view.controls.history_id.clone().unwrap(),
    };
    let graph = c.model().clone();
    let id = c.begin_basis();
    assert!(c.view.controls.history_id.is_none());
    assert!(c.view.controls.save_id.is_none());
    for action in [
        wire,
        save,
        undo,
        ConfirmPackage {
            candidate_id: id.clone(),
        },
        select("stale", &[B]),
        select(&id, &[A, B, B]),
        select(&id, &[C, "missing"]),
    ] {
        c.reject(action);
        assert_eq!(c.model(), &graph);
        assert_eq!(c.view.package.candidate_id.as_ref(), Some(&id));
        assert!(c.view.package.bound.is_none());
    }
    c.send(
        DiscardPackage {
            candidate_id: id.clone(),
        },
        Outcome::Cancelled,
    );
    c.reject(select(&id, &[A, B]));
    assert_eq!(c.model(), &graph);

    let id = c.begin_basis();
    c.ok(select(&id, &[B, A]));
    assert_eq!(c.view.controls.phase, Phase::Confirming);
    c.reject(select(&id, &[C]));
    c.reattach();
    c.finish(Outcome::Cancelled);
    assert_eq!(c.model(), &graph);
    assert!(c.view.package.bound.is_none() && c.view.package.candidate.is_none());
    c.reject(select(&id, &[A, B]));
    c.select_basis(&[B, A]);
}

#[test]
fn choosing_the_same_basis_again_keeps_history_and_layout_redo() {
    let mut c = fresh();
    c.create_blank("同一历史");
    c.select_basis(&[A, C]);
    let valve = c.place(Valve, 415., 15.);
    c.back();
    let original = c.model().clone();
    c.select_basis(&[C, A]);
    assert_eq!(c.model(), &original);
    c.forward();
    assert_eq!(c.symbol_x(&valve), 415.);
    c.back();
    c.select_basis(&[A, B]);
    assert!(c.view.controls.topology.as_ref().unwrap().redo_id.is_none());
    c.back();
    assert_eq!(c.model().components, original.components);
    assert!(c.view.package.bound.is_none());
    c.back();
    assert!(c.model().components.is_empty() && c.model().property_package_id.is_none());
    c.forward();
    assert!(c.view.package.bound.is_none());
    assert_eq!(c.model().components, original.components);
    c.select_basis(&[A, C]);
    c.forward();
    assert!(c.view.package.bound.is_none());
    assert_eq!(c.model().components[1].id, B);
    c.quiet_model();
}

#[test]
fn reentrant_selection_cannot_change_the_subset_frozen_at_confirmation() {
    let mut c = fresh();
    c.create_blank("在途");
    c.ok(SelectPackage);
    c.reject(SelectPackage);
    c.finish(Outcome::Accepted);
    let candidate_id = c.view.package.candidate_id.clone().unwrap();
    c.ok(select(&candidate_id, &[D]));
    c.reject(select(&candidate_id, &[C]));
    c.reject(DiscardPackage { candidate_id });
    c.finish(Outcome::Accepted);
    assert_eq!(c.model().components.len(), 1);
    assert_eq!(c.model().components[0].id, D);
    c.quiet_model();
}

#[test]
fn replacing_the_reviewed_payload_with_identical_bytes_revokes_binding_without_an_edit() {
    let mut c = fresh();
    c.create_blank("核对文件");
    c.select_basis(&[A, B]);
    let before = c.model().clone();
    let candidate = c.begin_basis();
    let project = c.w.project.as_ref().unwrap();
    let payload = &project.candidate.as_ref().unwrap().package.files().payload;
    let original = payload.with_extension("original");
    fs::rename(payload, &original).unwrap();
    fs::copy(original, payload).unwrap();
    c.ok(select(&candidate, &[C]));
    let rejected = c.finish(Outcome::Rejected).unwrap();
    assert_eq!(rejected.code, "property_package.resource_unavailable");
    assert!(c.view.package.bound.is_none());
    assert!(c.view.package.candidate.is_none());
    assert_eq!(c.model(), &before);
    c.reject(select(&candidate, &[A, B]));
    c.select_basis(&[B, A]);
    assert_eq!(c.model(), &before);
    c.back();
    assert!(c.model().property_package_id.is_none());
}
