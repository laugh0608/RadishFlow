//! Drive the public authoring protocol. No synthetic workspace, saved plan
//! substitutions or internal run entry points are available to this client.
use super::Fixture;
use radishflow_studio::pr76_workbench::{Command::*, *};
use std::time::{Duration, Instant};

pub(super) struct Client {
    host: Workbench,
    session: String,
    page: String,
    serial: u64,
    pub view: Box<Snapshot>,
}

fn full(reply: Reply) -> Box<Snapshot> {
    assert_eq!(reply.outcome, Outcome::Accepted, "{:?}", reply.diagnostic);
    let Some(Update::Snapshot(view)) = reply.data else {
        panic!("expected complete workbench snapshot");
    };
    view
}

impl Client {
    pub fn attach(f: &Fixture) -> Self {
        let mut host = Workbench::with_library(f.root.canonicalize().unwrap(), "m08-dev").unwrap();
        let reply = host.dispatch(Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: "1".into(),
            view_id: String::new(),
            session_id: String::new(),
            action: AttachWorkbench,
        });
        let mut c = Self {
            host,
            session: reply.session_id.clone(),
            page: reply.view_id.clone(),
            serial: 1,
            view: full(reply),
        };
        c.send(ListCases);
        c
    }

    pub fn reopen(mut self, f: &Fixture) -> Self {
        let active = self.library().active.as_ref().unwrap();
        let id = active.case_id.clone();
        let base = active.base_version;
        let sha = self.view.controls.saved_sha256.clone();
        self.send(CloseCase);
        drop(self);

        let mut c = Self::attach(f);
        let [entry] = c.library().entries.as_slice() else {
            panic!("expected only the original modeling case");
        };
        assert_eq!(entry.case_id, id);
        assert_eq!(entry.base_version, base);
        c.send(OpenCase {
            case_id: id,
            preview_id: entry.preview_id.clone().unwrap(),
        });
        assert_eq!(c.view.controls.saved_sha256, sha);
        assert_eq!(c.view.controls.mode, RunMode::Paused);
        assert!(c.view.controls.reviewing_saved && c.view.result.is_none());
        assert!(c.view.package.bound.is_none() && c.view.controls.history_id.is_none());
        c
    }

    pub(super) fn dispatch(&mut self, action: Command) -> Reply {
        self.serial += 1;
        self.host.dispatch(Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: self.serial.to_string(),
            session_id: self.session.clone(),
            view_id: self.page.clone(),
            action,
        })
    }

    pub fn send(&mut self, action: Command) {
        let mut reply = self.dispatch(action);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert_eq!(reply.outcome, Outcome::Accepted, "{:?}", reply.diagnostic);
            self.session = reply.session_id;
            self.view = full(self.dispatch(GetSnapshot));
            let phase = self.view.controls.phase;
            if phase == Phase::Idle {
                break;
            }
            reply = loop {
                if let Some(reply) = self.host.poll() {
                    break reply;
                }
                assert!(Instant::now() < deadline, "waiting for {phase:?}");
                std::thread::sleep(Duration::from_millis(1));
            };
        }
    }

    pub fn blocked(&mut self, status: PreflightStatus) {
        let controls = &self.view.controls;
        assert_eq!(controls.preflight.as_ref().unwrap().status, status);
        assert!(!controls.can_resume && controls.run_id.is_none() && self.view.result.is_none());
        assert_eq!(self.dispatch(ResumeAuto).outcome, Outcome::Rejected);
        self.send(GetSnapshot);
        assert!(self.view.result.is_none() && self.view.issue.is_none());
    }

    pub fn library(&self) -> &LibraryView {
        self.view.library.as_ref().unwrap()
    }

    pub fn graph(&self) -> &GraphView {
        self.view.graph.as_ref().unwrap()
    }

    pub fn freeze(&mut self, name: &str) -> ModelVersion {
        let history = self.library().model_history.as_ref().unwrap();
        let number = history.versions.len();
        let result = self.view.result.clone();
        self.send(FreezeModelVersion {
            version_id: history.version_id.clone().unwrap(),
            name: name.into(),
            note: String::new(),
            confirm_upgrade: number == 1,
        });
        assert_eq!(self.view.result, result);
        assert!(!self.view.controls.dirty);
        let history = self.library().model_history.as_ref().unwrap();
        assert_eq!(history.versions.len(), number + 1);
        let version = &history.versions[number];
        assert_eq!(version.number as usize, number);
        assert_eq!(
            self.view.controls.saved_sha256.as_ref(),
            Some(&version.sha256)
        );
        version.clone()
    }

    pub fn restore(&mut self, version: &ModelVersion) {
        let old = self.session.clone();
        self.send(ContinueModelVersion {
            version_id: self
                .library()
                .model_history
                .as_ref()
                .unwrap()
                .version_id
                .clone()
                .unwrap(),
            snapshot_id: version.snapshot_id.clone(),
            choice: BranchChoice::Continue,
            confirm_upgrade: false,
        });
        assert_ne!(old, self.session);
        assert_eq!(
            self.library().active.as_ref().unwrap().base_version,
            version.number
        );
        assert_eq!(
            self.view.controls.saved_sha256.as_ref(),
            Some(&version.sha256)
        );
        assert_eq!(self.view.controls.mode, RunMode::Paused);
        assert!(self.view.controls.reviewing_saved && self.view.result.is_none());
        assert!(self.view.package.bound.is_none() && self.view.controls.history_id.is_none());
        if version.inputs.package_id.is_some() {
            self.bind(version.inputs.component_ids.clone());
            assert_eq!(self.view.controls.mode, RunMode::Paused);
            assert!(self.view.result.is_none() && !self.view.controls.dirty);
        }
    }

    pub fn bind(&mut self, component_ids: Vec<String>) {
        self.send(SelectPackage);
        self.send(ConfirmComponents {
            candidate_id: self.view.package.candidate_id.clone().unwrap(),
            component_ids,
        });
        assert!(self.view.package.bound.is_some());
    }

    pub fn place(&mut self, kind: PlacementKind, x: f64, y: f64) -> String {
        let prior = self.graph().clone();
        self.send(PlaceUnit {
            kind,
            x,
            y,
            place_id: self
                .view
                .controls
                .layout
                .as_ref()
                .unwrap()
                .place_id
                .clone()
                .unwrap(),
        });
        self.graph()
            .units
            .iter()
            .find(|u| !prior.units.iter().any(|prev| prev.id == u.id))
            .unwrap()
            .id
            .clone()
    }

    pub fn wire(&mut self, from: &str, port: &str, to: Option<&str>) -> String {
        self.edit(TopologyEdit::Connect {
            source: endpoint(from, port),
            sink: to.map(|u| endpoint(u, "inlet")),
        })
        .stream_id
        .unwrap()
    }

    pub fn edit(&mut self, edit: TopologyEdit) -> TopologyPreview {
        self.send(PreviewTopology {
            edit_id: self
                .view
                .controls
                .topology
                .as_ref()
                .unwrap()
                .edit_id
                .clone()
                .unwrap(),
            edit,
        });
        let preview = self
            .view
            .controls
            .topology
            .as_ref()
            .unwrap()
            .preview
            .clone()
            .unwrap();
        self.send(ConfirmTopology {
            preview_id: preview.preview_id.clone(),
        });
        preview
    }

    fn draft(&self, unit: &str) -> &DraftView {
        self.view.drafts.iter().find(|d| d.unit_id == unit).unwrap()
    }

    pub fn apply(&mut self, unit: &str) {
        let draft = self.draft(unit);
        self.send(ApplyDraft {
            submission_id: draft
                .submission_id
                .clone()
                .unwrap_or_else(|| panic!("{draft:?}")),
            intent: ApplyIntent::Apply,
        });
    }

    fn equipment(&mut self, unit: &str, edit: EquipmentEdit) {
        self.send(EditEquipment {
            draft_id: self.draft(unit).draft_id.clone(),
            unit_id: unit.into(),
            edit,
        });
    }

    pub fn mode(&mut self, unit: &str, mode: EquipmentMode) {
        self.equipment(unit, EquipmentEdit::Mode { mode });
    }

    pub fn specify(&mut self, unit: &str, target: EquipmentTarget, text: &str) {
        self.equipment(
            unit,
            EquipmentEdit::Cell {
                target,
                edit: FeedEdit::Replace { text: text.into() },
            },
        );
        self.apply(unit);
    }

    pub fn feed_cell(&mut self, unit: &str, target: FeedTarget, text: &str) {
        self.send(EditFeed {
            draft_id: self.draft(unit).draft_id.clone(),
            unit_id: unit.into(),
            target,
            edit: FeedEdit::Replace { text: text.into() },
        });
    }

    pub fn feed(&mut self, unit: &str, mol_percent: [&str; 4]) {
        self.feed_cell(unit, FeedTarget::Temperature, "330");
        self.feed_cell(unit, FeedTarget::Pressure, "5");
        self.feed_cell(unit, FeedTarget::Flow, "10");
        for ((id, _, _), amount) in super::FEED.into_iter().zip(mol_percent) {
            self.feed_cell(
                unit,
                FeedTarget::Fraction {
                    component_id: id.into(),
                },
                amount,
            );
        }
        self.apply(unit);
    }
}

pub(super) fn endpoint(unit: &str, port: &str) -> TopologyPort {
    TopologyPort {
        unit_id: unit.into(),
        port: port.into(),
    }
}
