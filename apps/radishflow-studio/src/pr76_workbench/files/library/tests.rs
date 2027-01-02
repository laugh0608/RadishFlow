mod modeling;
mod profiles;
use super::*;
use crate::pr76_workbench::projection;
use rf_ui::{pr76_edit::Specification, pr76_feed::FeedInput};
use std::time::UNIX_EPOCH;

fn apply_feed(app: &mut AppState, edit: impl FnOnce(&mut FeedInput)) -> VersionInputs {
    let unit = "u-feed".into();
    let mut feed = FeedInput::read(&app.workspace.document.flowsheet, &unit).unwrap();
    edit(&mut feed);
    let checkpoint = app.workspace.project_departure_checkpoint();
    assert!(
        app.apply_pr76_specification(&checkpoint, &unit, Specification::Feed(feed), UNIX_EPOCH)
            .unwrap()
    );
    VersionInputs::from_graph(&projection::graph(&app.workspace)).unwrap()
}

#[test]
fn each_feed_change_survives_history_reload_and_only_legacy_versions_export() {
    let root = PropertyPackageCacheRoot::temporary("pr76-feed-history").unwrap();
    let library = Library::grant(&root.path().canonicalize().unwrap(), "test").unwrap();
    let mut created = library.clone().create("进料").unwrap();
    assert!(!created.activate().unwrap());
    let Prepared {
        mut app,
        copy,
        mut managed,
        ..
    } = created;
    let original = managed.history.as_ref().unwrap().saved.clone();
    let pressure = apply_feed(&mut app, |feed| feed.pressure_pa = 4_900_000.0);
    assert!(pressure.pressure_specified && !pressure.temperature_specified);
    managed.save(&mut app, &copy, None).unwrap();
    assert!(managed.entry.differs_from_base && managed.entry.differs_from_v0);
    assert_eq!(managed.history.as_ref().unwrap().saved, pressure);
    managed.save(&mut app, &copy, Some(("绝压", ""))).unwrap();
    let explicit = apply_feed(&mut app, |feed| {
        feed.pressure_pa = original.feed_pressure_pa
    });
    assert_eq!(
        explicit,
        VersionInputs {
            pressure_specified: true,
            ..original.clone()
        }
    );
    managed
        .save(&mut app, &copy, Some(("显式绝压", "")))
        .unwrap();
    let rate = apply_feed(&mut app, |feed| feed.molar_flow_mol_s = 12.25);
    managed.save(&mut app, &copy, Some(("流量", ""))).unwrap();
    let recipe = apply_feed(&mut app, |feed| {
        feed.fractions.insert("comp-a".into(), 0.0);
        feed.fractions.insert("comp-b".into(), 0.4);
    });
    managed.save(&mut app, &copy, Some(("组成", ""))).unwrap();
    let duplicate = managed
        .save(&mut app, &copy, Some(("重复", "")))
        .unwrap_err();
    assert_eq!(duplicate.code, "studio.case.duplicate_version");
    let entry = &library.list().unwrap().entries[0];
    let preview = entry.preview_id.as_ref().unwrap();
    let mut reopened = library.clone().open(&entry.case_id, preview).unwrap();
    assert!(reopened.activate().unwrap());
    assert_eq!(reopened.managed.history, managed.history);
    assert_eq!(
        VersionInputs::from_graph(&projection::graph(&reopened.app.workspace)).unwrap(),
        recipe
    );
    let versions = &reopened.managed.history.as_ref().unwrap().versions;
    assert_eq!(versions.len(), 5);
    for (version, expected) in versions
        .iter()
        .zip([original, pressure, explicit, rate, recipe])
    {
        assert_eq!(version.inputs, expected);
        assert_eq!(version.can_export_v1, version.number == 0);
    }
    let export = library
        .preview_export(&entry.case_id, preview, Some(&managed))
        .unwrap();
    assert!(
        export
            .select(&export.view.fork_id, &versions[0].snapshot_id)
            .is_ok()
    );
    let latest = &versions[4];
    let Err(error) = export.select(&export.view.fork_id, &latest.snapshot_id) else {
        panic!("extended feed reached the v1 file picker");
    };
    assert_eq!(error.code, "studio.delivery.feed_outside_v1");
    let fork = library.preview_fork(&entry.case_id, preview).unwrap();
    let selected = fork
        .select(&fork.view.fork_id, &latest.snapshot_id)
        .unwrap();
    let mut forked = library.fork("复刻进料", selected).unwrap();
    assert!(forked.activate().unwrap());
    let initial = &forked.managed.history.as_ref().unwrap().versions[0];
    assert_eq!(initial.sha256, latest.sha256);
    assert_eq!(initial.inputs, latest.inputs);
    assert!(!initial.can_export_v1);
}

#[test]
fn keeping_saved_and_dirty_edits_preserves_each_recipe_and_recovers_only_unreferenced_bodies() {
    let root = PropertyPackageCacheRoot::temporary("pr76-feed-recovery").unwrap();
    let library = Library::grant(&root.path().canonicalize().unwrap(), "test").unwrap();
    let mut created = library.clone().create("分支").unwrap();
    created.activate().unwrap();
    let Prepared {
        mut app,
        copy,
        mut managed,
        ..
    } = created;
    let saved = apply_feed(&mut app, |feed| feed.molar_flow_mol_s = 8.0);
    managed.save(&mut app, &copy, None).unwrap();
    let dirty = apply_feed(&mut app, |feed| {
        feed.fractions.insert("comp-a".into(), 0.2);
        feed.fractions.insert("comp-b".into(), 0.2);
    });
    let v0 = managed.history.as_ref().unwrap().versions[0]
        .snapshot_id
        .clone();
    let mut switched = managed.branch(app, &copy, &v0, BranchChoice::Keep).unwrap();
    switched.activate().unwrap();
    let history = switched.managed.history.as_ref().unwrap();
    assert_eq!(history.base_snapshot_id, v0);
    assert_eq!(history.versions.len(), 3);
    assert_eq!(history.versions[1].inputs, saved);
    assert_eq!(history.versions[2].inputs, dirty);
    let dir = library.root.case(&switched.managed.entry.case_id);
    let mut extra: serde_json::Value = serde_json::from_slice(saved::INITIAL).unwrap();
    extra["document"]["flowsheet"]["streams"]["s-feed"]["total_molar_flow_mol_s"] =
        serde_json::json!(9.0);
    let bytes = serde_json::to_vec(&extra).unwrap();
    let orphan = dir.join(format!("work-{}.rfproj.json", sha256_hex(&bytes)));
    write_new(&orphan, &bytes).unwrap();
    let listing = library.list().unwrap();
    assert!(listing.recovery.is_some());
    assert!(!orphan.exists());
    let entry = &listing.entries[0];
    let reopened = library
        .open(&entry.case_id, entry.preview_id.as_ref().unwrap())
        .unwrap();
    assert_eq!(reopened.managed.history.as_ref().unwrap(), history);
}
