//! Exercise the real review, paste and submission paths on two independent
//! trains. Only the in-memory model changes. No new case format is implied.
use super::super::{Library, Project};
use super::*;
use crate::PropertyPackageCacheRoot;
use rf_model::Flowsheet;
use rf_ui::flow_plan::{FlowPlanConfiguration, FlowPlanState};

struct Model {
    project: Project,
    session: EditSession,
    editing: Editing,
    _root: PropertyPackageCacheRoot,
}

impl Model {
    fn new() -> Self {
        let root = PropertyPackageCacheRoot::temporary("pr76-edit-owners").unwrap();
        let mut case = Library::grant(&root.path().canonicalize().unwrap(), "test")
            .unwrap()
            .create("并列进料")
            .unwrap();
        case.activate().unwrap();
        let workspace = &mut case.app.workspace;
        let graph = &mut workspace.document.flowsheet;
        let feed = graph.unit(&"u-feed".into()).unwrap().clone();
        let heater = graph.unit(&"u-heater".into()).unwrap().clone();
        let source = graph.stream(&"s-feed".into()).unwrap().clone();
        let product = graph.stream(&"s-heated".into()).unwrap().clone();
        graph.units.clear();
        graph.streams.clear();
        for (a, b, s, t) in [
            ("feed-west", "heater-west", "in-west", "out-west"),
            ("feed-east", "heater-east", "in-east", "out-east"),
        ] {
            let (mut f, mut h) = (feed.clone(), heater.clone());
            f.id = a.into();
            h.id = b.into();
            f.ports[0].stream_id = Some(s.into());
            h.ports[0].stream_id = Some(s.into());
            h.ports[1].stream_id = Some(t.into());
            let (mut i, mut o) = (source.clone(), product.clone());
            i.id = s.into();
            o.id = t.into();
            graph.insert_stream(i).unwrap();
            graph.insert_stream(o).unwrap();
            graph.insert_unit(f).unwrap();
            graph.insert_unit(h).unwrap();
        }
        workspace.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
            heat_duties_w: BTreeMap::from([
                ("heater-west".into(), 28_000.0),
                ("heater-east".into(), 44_000.0),
            ]),
        });
        Self {
            project: Project {
                app: *case.app,
                copy: case.copy,
                managed: Some(case.managed),
                reviewing_saved: false,
                binding: None,
                candidate: None,
                heater: Default::default(),
                package_error: None,
                history_id: token(),
                save_id: token(),
                canvas: Default::default(),
                topology: Default::default(),
                basis: Default::default(),
                preflight: None,
            },
            session: EditSession::default(),
            editing: Editing::default(),
            _root: root,
        }
    }

    fn views(&mut self) -> Vec<DraftView> {
        self.editing.refresh(&self.project, &mut self.session)
    }

    fn view(&mut self, id: &str) -> DraftView {
        self.views().into_iter().find(|d| d.unit_id == id).unwrap()
    }

    fn feed(&mut self, id: &str) -> Box<FeedDraftView> {
        self.view(id).feed.unwrap()
    }

    fn edit(&mut self, id: &str, target: FeedTarget, text: &str) {
        let current = self.view(id);
        self.editing
            .edit_feed(
                &mut self.session,
                &current.draft_id,
                id,
                target,
                FeedEdit::Replace { text: text.into() },
            )
            .unwrap();
    }

    fn paste(&mut self, id: &str, edit: PasteEdit) -> Result<(), Diagnostic> {
        let view = self.view(id);
        self.editing.paste_feed(
            &self.project,
            &mut self.session,
            &view.draft_id,
            id,
            &view.feed.unwrap().stream_id,
            edit,
        )
    }

    fn preview(&mut self, id: &str, text: &str) -> String {
        let component_ids = self
            .feed(id)
            .fractions
            .into_iter()
            .map(|f| f.component_id)
            .collect();
        self.paste(
            id,
            PasteEdit::Preview {
                anchor: "comp-a".into(),
                component_ids,
                source_unit: "mol%".into(),
                text: text.into(),
            },
        )
        .unwrap();
        self.feed(id).paste.unwrap().preview_id
    }

    fn apply(&mut self, view: &DraftView, intent: ApplyIntent) -> Result<bool, Diagnostic> {
        self.editing.apply(
            &mut self.project.app,
            &mut self.session,
            None,
            view.submission_id.as_deref().unwrap(),
            intent,
        )
    }
}

#[test]
fn unit_bound_reviews_isolate_two_heaters_and_two_feeds() {
    let mut m = Model::new();
    let views = m.views();
    assert_eq!(views.len(), 4);
    assert_eq!(views, m.views());
    for view in views {
        assert!(view.can_edit && !view.dirty);
        assert_eq!(serde_json::to_value(&view).unwrap()["unitId"], view.unit_id);
        if let Some(feed) = view.feed {
            assert_eq!(view.unit_id, feed.unit_id);
        }
    }
    let east = m.view("feed-east");
    let west = m.view("feed-west");
    assert!(
        m.editing
            .edit_feed(
                &mut m.session,
                &west.draft_id,
                "feed-east",
                FeedTarget::Flow,
                FeedEdit::Replace { text: "15".into() },
            )
            .is_err()
    );
    assert!(
        m.editing
            .update(&mut m.session, FieldKey::HeaterDuty, &east.draft_id, "50")
            .is_err()
    );
    m.edit("feed-west", FeedTarget::Flow, "12");
    assert_eq!(m.view("feed-east"), east);
    let heater = m.view("heater-east");
    m.editing
        .switch(&mut m.session, &heater.draft_id, PowerUnit::Kw)
        .unwrap();
    let kw = m.view("heater-east");
    assert_eq!((kw.text.as_str(), kw.unit.as_str()), ("44", "kW"));
    m.editing
        .update(&mut m.session, kw.field, &kw.draft_id, "47")
        .unwrap();
    let west_heat = m.view("heater-west");
    m.editing
        .update(
            &mut m.session,
            west_heat.field,
            &west_heat.draft_id,
            "31000",
        )
        .unwrap();
    let submitted = m.view("heater-east");
    let other = m.view("heater-west");
    assert!(m.apply(&submitted, ApplyIntent::DutyEnter).unwrap());
    assert!(m.apply(&other, ApplyIntent::DutyEnter).is_err());
    assert!(m.apply(&submitted, ApplyIntent::DutyEnter).is_err());
    let FlowPlanConfiguration::Pr76 { heat_duties_w } = m.project.app.workspace.flow_plan.current()
    else {
        panic!("expected PR76")
    };
    assert_eq!(heat_duties_w[&"heater-east".into()], 47_000.0);
    assert_eq!(heat_duties_w[&"heater-west".into()], 28_000.0);
    let renewed = m.view("heater-west");
    assert_ne!(renewed.draft_id, other.draft_id);
    assert_eq!(renewed.text, "31000");
    assert!(m.editing.discard(&mut m.session, &other.draft_id).is_err());
    m.editing
        .discard(&mut m.session, &renewed.draft_id)
        .unwrap();
    assert_eq!(m.view("heater-west").text, west_heat.text);
    assert_eq!(m.session.drafts.pending_count(), 1);
    assert_eq!(m.feed("feed-west").flow.text, "12");
}

fn accept(preview_id: String) -> PasteEdit {
    PasteEdit::Accept {
        preview_id,
        index: 0,
    }
}

#[test]
fn previews_and_local_reverts_are_independent_per_outlet() {
    let mut m = Model::new();
    let before = m.project.app.clone();
    let west = m.preview("feed-west", "23\t17");
    let east = m.preview("feed-east", "24\t16");
    assert!(m.paste("feed-east", accept(west.clone())).is_err());
    let reviewed = m.view("feed-west");
    assert!(
        m.editing
            .paste_feed(
                &m.project,
                &mut m.session,
                &reviewed.draft_id,
                "feed-west",
                "in-east",
                accept(west.clone()),
            )
            .is_err()
    );
    m.paste("feed-east", accept(east)).unwrap();
    m.paste("feed-west", accept(west.clone())).unwrap();
    assert!(m.paste("feed-west", accept(west)).is_err());
    assert_eq!(m.feed("feed-east").fractions[0].cell.text, "24");
    assert_eq!(m.feed("feed-west").fractions[0].cell.text, "23");
    m.edit("feed-west", FeedTarget::Flow, "12");
    m.paste("feed-east", PasteEdit::Revert).unwrap();
    assert!(!m.view("feed-east").dirty);
    assert!(m.feed("feed-west").can_revert_paste);
    m.paste("feed-west", PasteEdit::Revert).unwrap();
    let f = m.feed("feed-west");
    assert_eq!(f.fractions[0].cell.text, "22");
    assert_eq!(f.flow.text, "12");
    assert!(!f.can_revert_paste);
    assert_eq!(m.project.app, before);
}

#[test]
fn one_feed_applies_atomically_while_unrelated_composition_can_still_revert() {
    let mut m = Model::new();
    let before = m.project.app.workspace.document.clone();
    for (id, raw) in [("feed-west", "23\t17"), ("feed-east", "24\t16")] {
        let preview = m.preview(id, raw);
        m.paste(id, accept(preview)).unwrap();
    }
    let pending = m.view("feed-east");
    let old = m.preview("feed-east", "25\t15");
    m.edit("feed-west", FeedTarget::Temperature, "340");
    m.edit("feed-west", FeedTarget::Pressure, "4.9");
    m.edit("feed-west", FeedTarget::Flow, "13");
    let submission = m.view("feed-west");
    assert_eq!(m.project.app.workspace.document, before);
    assert!(m.apply(&submission, ApplyIntent::Apply).unwrap());
    assert!(m.apply(&submission, ApplyIntent::Apply).is_err());
    let after = &m.project.app.workspace.document;
    assert_eq!(after.revision, before.revision + 1);
    let stream = after.flowsheet.stream(&"in-west".into()).unwrap();
    assert_eq!(stream.temperature_k, 340.0);
    assert_eq!(stream.pressure_pa, 4_900_000.0);
    assert_eq!(stream.total_molar_flow_mol_s, 13.0);
    assert_eq!(stream.overall_mole_fractions[&"comp-a".into()], 0.23);
    assert_eq!(
        after.flowsheet.stream(&"in-east".into()).unwrap(),
        before.flowsheet.stream(&"in-east".into()).unwrap(),
    );
    assert!(!m.feed("feed-west").can_revert_paste);
    assert!(m.apply(&pending, ApplyIntent::Apply).is_err());
    assert!(m.paste("feed-east", accept(old)).is_err());
    assert!(m.feed("feed-east").can_revert_paste);
    m.paste("feed-east", PasteEdit::Revert).unwrap();
    assert_eq!(m.session.drafts.pending_count(), 0);
    m.project
        .app
        .undo_document_command(SystemTime::now())
        .unwrap();
    assert_eq!(m.project.app.workspace.document.flowsheet, before.flowsheet);
}

#[test]
fn stale_outlet_can_only_be_discarded_and_reconnection_needs_a_new_review() {
    let mut m = Model::new();
    m.edit("feed-west", FeedTarget::Flow, "12");
    let reviewed = m.view("feed-west");
    let preview = m.preview("feed-west", "23\t17");
    let id = UnitId::from("feed-west");
    let flow = &mut m.project.app.workspace.document.flowsheet;
    flow.units.get_mut(&id).unwrap().ports[0].stream_id = None;
    assert!(
        m.editing
            .paste_feed(
                &m.project,
                &mut m.session,
                &reviewed.draft_id,
                id.as_str(),
                "in-west",
                accept(preview),
            )
            .is_err()
    );
    assert!(m.apply(&reviewed, ApplyIntent::Apply).is_err());
    let expired = m.view(id.as_str());
    assert!(!expired.can_edit && expired.dirty && expired.feed.is_none());
    assert!(expired.submission_id.is_none() && expired.diagnostic.is_some());
    assert!(
        m.editing
            .discard(&mut m.session, &reviewed.draft_id)
            .is_err()
    );
    m.editing
        .discard(&mut m.session, &expired.draft_id)
        .unwrap();
    let missing = m.view(id.as_str());
    assert!(!missing.can_edit && !missing.dirty && missing.feed.is_none());
    assert_eq!(missing.diagnostic.unwrap().code, "studio.pr76.feed_outlet");
    assert!(m.view("feed-east").can_edit);
    let flow = &mut m.project.app.workspace.document.flowsheet;
    flow.units.get_mut(&id).unwrap().ports[0].stream_id = Some("in-west".into());
    let current = m.view(id.as_str());
    assert_ne!(current.draft_id, reviewed.draft_id);
    assert!(current.can_edit && !current.dirty);
    assert_eq!(current.feed.unwrap().flow.text, "10");
}

#[test]
fn blank_graph_and_unsupported_specifications_never_offer_an_edit() {
    let mut m = Model::new();
    let w = &mut m.project.app.workspace;
    w.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
        heat_duties_w: BTreeMap::new(),
    });
    w.document
        .flowsheet
        .units
        .get_mut(&"heater-west".into())
        .unwrap()
        .parameters
        .outlet_temperature_k = Some(350.0);
    w.document.flowsheet.components.clear();
    let views = m.views();
    assert_eq!(views.len(), 4);
    for v in views {
        assert!(!v.can_edit && v.submission_id.is_none());
        assert!(v.diagnostic.unwrap().unit_ids.contains(&v.unit_id));
    }
    assert!(m.editing.discard(&mut m.session, "").is_err());
    m.project.app.workspace.document.flowsheet = Flowsheet::new("空白");
    assert!(m.views().is_empty());
    assert!(m.editing.controls.is_empty());
}

#[test]
fn component_changes_refresh_each_column_and_invalidate_affected_choices() {
    let mut m = Model::new();
    let west = m.preview("feed-west", "23\t17");
    m.paste("feed-west", accept(west)).unwrap();
    let old = m.preview("feed-west", "24\t16");
    let east = m.view("feed-east");
    m.editing
        .edit_feed(
            &mut m.session,
            &east.draft_id,
            "feed-east",
            FeedTarget::Fraction {
                component_id: "comp-a".into(),
            },
            FeedEdit::Switch {
                unit: "mol/mol".into(),
            },
        )
        .unwrap();
    m.edit(
        "feed-east",
        FeedTarget::Fraction {
            component_id: "comp-a".into(),
        },
        "1e-",
    );
    m.project
        .app
        .workspace
        .document
        .flowsheet
        .insert_component(rf_model::Component::new("extra", "Extra"))
        .unwrap();
    assert!(m.paste("feed-west", accept(old)).is_err());
    let f = m.feed("feed-west");
    assert!(f.paste.is_none() && !f.can_revert_paste);
    assert_eq!(f.fractions.len(), 5);
    assert!(f.fractions.iter().all(|f| f.cell.unit == "mol%"));
    assert_eq!(f.fractions[4].component_id, "extra");
    assert!(f.fractions[4].cell.text.is_empty());
    let east = m.feed("feed-east");
    assert_eq!(east.fractions[0].cell.text, "1e-");
    assert!(east.fractions.iter().all(|f| f.cell.unit == "mol/mol"));
    m.edit(
        "feed-west",
        FeedTarget::Fraction {
            component_id: "extra".into(),
        },
        "0",
    );
    m.project
        .app
        .workspace
        .document
        .flowsheet
        .components
        .remove(&"extra".into())
        .unwrap();
    let west = m.view("feed-west");
    assert!(west.dirty && !west.can_edit && west.feed.is_none());
    assert!(west.submission_id.is_none());
    assert_eq!(m.feed("feed-east").fractions.len(), 4);
}
