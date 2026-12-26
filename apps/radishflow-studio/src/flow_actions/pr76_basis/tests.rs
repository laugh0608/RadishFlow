use super::*;
use crate::{StudioProjectOpen, read_studio_project_for_editing};
use rf_model::{Flowsheet, MaterialStreamState, PhaseState};
use rf_property_package::load_pr76_property_package_files;
use rf_types::{PhaseLabel, StreamId};
use rf_ui::{
    BuiltinUnitKind, DocumentMetadata, DraftValue, FieldDraft, FlowsheetDocument,
    flow_plan::{FlowPlanDraft, FlowPlanState},
};
use std::{
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

const EDIT: FlowEditAccess = FlowEditAccess::Editable;

fn samples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/automation/pr76-v17-synthetic")
}

fn descriptor() -> Pr76PropertyPackageDescriptor {
    load_pr76_property_package_files(
        samples().join("full-manifest.json"),
        samples().join("full-payload.json"),
        UNIX_EPOCH,
    )
    .unwrap()
    .descriptor()
    .clone()
}

fn blank() -> AppState {
    let mut app = AppState::new(FlowsheetDocument::new(
        Flowsheet::new("Empty"),
        DocumentMetadata::new("pr76", "Empty", UNIX_EPOCH),
    ));
    app.workspace.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
        heat_duties_w: Default::default(),
    });
    app
}

fn apply(
    app: &mut AppState,
    package: &Pr76PropertyPackageDescriptor,
    ids: &BTreeSet<ComponentId>,
) -> bool {
    Pr76BasisEdit::prepare(app, EDIT, package, ids, UNIX_EPOCH)
        .unwrap()
        .commit(app, EDIT, UNIX_EPOCH)
        .unwrap()
}

#[test]
fn first_selecting_a_subset_or_drawing_a_feed_gives_the_same_formal_inputs() {
    let package = descriptor();
    let ids = BTreeSet::from(["comp-b".into(), "comp-c".into()]);
    let mut first = blank();
    let mut second = blank();
    assert!(apply(&mut first, &package, &ids));
    for app in [&mut first, &mut second] {
        app.create_builtin_unit(BuiltinUnitKind::Feed, UNIX_EPOCH)
            .unwrap();
    }
    assert!(apply(&mut second, &package, &ids));
    let flow = &first.workspace.document.flowsheet;
    assert_eq!(flow, &second.workspace.document.flowsheet);
    assert_eq!(flow.components.len(), 2);
    assert_eq!(flow.component(&"comp-b".into()).unwrap().name, "Medium");
    assert_eq!(flow.component(&"comp-c".into()).unwrap().name, "Heavy");
    assert_eq!(
        flow.property_package_id(),
        Some(package.manifest.package_id.as_str())
    );
    assert_eq!(second.workspace.command_history.len(), 2);
    assert!(matches!(
        second
            .workspace
            .command_history
            .current_entry()
            .unwrap()
            .command,
        DocumentCommand::SetPr76Basis { .. }
    ));
    let done = second.workspace.document.flowsheet.clone();
    second.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    let restored = &second.workspace.document.flowsheet;
    assert_eq!(restored.units, done.units);
    assert!(restored.components.is_empty());
    assert!(restored.property_package_id().is_none());
    second.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(second.workspace.document.flowsheet, done);
    second.mark_saved("synthetic.rfproj.json");
    let before = second.clone();
    assert!(!apply(&mut second, &package, &ids));
    assert_eq!(second, before);
    assert!(apply(&mut second, &package, &BTreeSet::new()));
    assert!(second.workspace.document.flowsheet.components.is_empty());
    assert_eq!(
        second.workspace.document.flowsheet.property_package_id(),
        done.property_package_id()
    );
}

#[test]
fn quaternary_manifest_order_does_not_rename_or_reorder_the_feed_on_package_change() {
    let mut package = descriptor();
    let StudioProjectOpen::Editable(mut app) =
        read_studio_project_for_editing(&samples().join("acyclic.rfproj.json")).unwrap()
    else {
        panic!("expected editable sample")
    };
    let flow = &mut app.workspace.document.flowsheet;
    let row = flow.components.get_mut(&"comp-b".into()).unwrap();
    row.name = "工程名称".into();
    row.formula = Some("custom".into());
    let ids = flow.components.keys().cloned().collect();
    assert_eq!(
        package.manifest.component_ids,
        ["comp-c", "comp-a", "comp-d", "comp-b"].map(ComponentId::from)
    );
    let mut expected = flow.clone();
    assert!(apply(&mut app, &package, &ids));
    let first = app.workspace.document.flowsheet.clone();
    package.manifest.package_id = "replacement".into();
    assert!(apply(&mut app, &package, &ids));
    expected
        .set_property_package_id(Some("replacement".into()))
        .unwrap();
    assert_eq!(app.workspace.document.flowsheet, expected);
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(app.workspace.document.flowsheet, first);
    assert_eq!(app.workspace.flow_plan.revision(), 0);
}

#[test]
fn incompatible_package_or_deselection_reports_every_affected_stream_without_losing_zero_fractions()
{
    let package = descriptor();
    let mut flow = Flowsheet::new("compositions");
    for id in ["comp-a", "comp-b"] {
        flow.insert_component(Component::new(id, id)).unwrap();
    }
    let mut feed = MaterialStreamState::new("feed", "Feed");
    feed.overall_mole_fractions = [("comp-a".into(), 1.), ("comp-b".into(), 0.)].into();
    flow.insert_stream(feed).unwrap();
    let mut outlet = MaterialStreamState::new("vapor", "Vapor");
    outlet.phases.push(PhaseState::new(
        PhaseLabel::Vapor,
        1.,
        [("comp-b".into(), 1.)].into(),
    ));
    flow.insert_stream(outlet).unwrap();
    let mut app = blank();
    app.workspace.document.flowsheet = flow;
    let ids: BTreeSet<ComponentId> = ["comp-a".into(), "comp-b".into()].into();
    assert!(apply(&mut app, &package, &ids));
    let mut smaller = package.clone();
    smaller.manifest.package_id = "replacement".into();
    smaller.components.retain(|c| c.id.as_str() != "comp-b");
    smaller
        .manifest
        .component_ids
        .retain(|id| id.as_str() != "comp-b");
    let original = app.clone();
    for (candidate, selection) in [
        (&package, BTreeSet::from(["comp-a".into()])),
        (&smaller, ids),
    ] {
        let err =
            Pr76BasisEdit::prepare(&app, EDIT, candidate, &selection, UNIX_EPOCH).unwrap_err();
        let report = err.context();
        assert_eq!(
            report.related_component_ids(),
            &[ComponentId::from("comp-b")]
        );
        assert_eq!(
            report.related_stream_ids(),
            &[StreamId::from("feed"), StreamId::from("vapor")]
        );
        assert_eq!(app, original);
    }
}

#[test]
fn read_only_legacy_drafts_new_session_and_expiry_cannot_consume_a_prepared_change() {
    let mut package = descriptor();
    let expiry = UNIX_EPOCH + Duration::from_secs(1);
    package.manifest.expires_at = Some(expiry);
    let ids = BTreeSet::from(["comp-a".into()]);
    let app = blank();
    let prepared = Pr76BasisEdit::prepare(&app, EDIT, &package, &ids, UNIX_EPOCH).unwrap();
    let mut pending = app.clone();
    pending.workspace.drafts.fields.insert(
        "feed".into(),
        DraftValue::Text(FieldDraft::new("1e-".into())),
    );
    let mut plan = app.clone();
    let draft = FlowPlanDraft::new(&plan.workspace, FlowPlanConfiguration::Acyclic);
    plan.workspace.flow_plan.set_draft(draft);
    let mut legacy = app.clone();
    legacy.workspace.flow_plan = FlowPlanState::default();
    let mut changed = app.clone();
    changed
        .create_builtin_unit(BuiltinUnitKind::Heater, UNIX_EPOCH)
        .unwrap();
    for (mut target, access, at, diagnostic) in [
        (
            app.clone(),
            FlowEditAccess::ReadOnly,
            UNIX_EPOCH,
            "studio.pr76.not_editable",
        ),
        (legacy, EDIT, UNIX_EPOCH, "studio.pr76.not_editable"),
        (pending, EDIT, UNIX_EPOCH, "studio.pr76.pending_edits"),
        (plan, EDIT, UNIX_EPOCH, "studio.pr76.pending_edits"),
        (app, EDIT, expiry, "studio.pr76.expired"),
        (blank(), EDIT, UNIX_EPOCH, "studio.pr76.stale_selection"),
        (changed, EDIT, UNIX_EPOCH, "studio.pr76.stale_selection"),
    ] {
        let before = target.clone();
        let err = prepared
            .clone()
            .commit(&mut target, access, at)
            .unwrap_err();
        assert_eq!(err.context().diagnostic_code(), Some(diagnostic));
        assert_eq!(target, before);
    }
}

#[test]
fn component_application_never_accepts_remote_incomplete_or_inconsistent_descriptors() {
    let app = blank();
    let mut remote = descriptor();
    let mut incomplete = remote.clone();
    let mut inconsistent = remote.clone();
    remote.manifest.source = PropertyPackageSource::RemoteDerivedPackage;
    incomplete
        .implemented_capabilities
        .retain(|c| *c != ThermoCapability::Pr76EnthalpyAndPh);
    inconsistent.manifest.component_ids.swap(1, 2);
    for candidate in [remote, incomplete, inconsistent] {
        let error = Pr76BasisEdit::prepare(&app, EDIT, &candidate, &BTreeSet::new(), UNIX_EPOCH)
            .unwrap_err();
        assert_eq!(
            error.context().diagnostic_code(),
            Some("studio.pr76.invalid_basis")
        );
    }
}
