//! Only explicit consent may publish the first package-bearing working copy.
//! The previous graph, V0, presentation and library entry remain independent.
use super::*;

fn resolve(id: &str, confirm: bool) -> Command {
    ResolveUpgrade {
        upgrade_id: id.into(),
        confirm,
    }
}

#[test]
fn upgrading_is_revocable_on_both_save_paths_and_closing_does_not_waive_consent() {
    let mut c = fresh();
    let path = c.create_blank("升级");
    let v0 = path.with_file_name("v0.rfproj.json");
    let original = fs::read(&v0).unwrap();
    let (feed, _) = c.export_feed(220.);
    c.save_managed();
    let old = json(&path);
    let previous = fs::read(&path).unwrap();
    c.select_basis(&[B, A]);
    let graph = c.model().clone();
    let drag = c.movement(&feed, 123., 45.);
    let save = SaveCopy {
        save_id: c.view.controls.save_id.clone().unwrap(),
    };
    let upgrade = c.upgrade_prompt();
    for action in [save, drag, SelectPackage, resolve("other", true)] {
        c.reject(action);
        assert_eq!(c.basis().upgrade_id.as_ref(), Some(&upgrade));
        assert_eq!(c.model(), &graph);
        assert_eq!(fs::read(&path).unwrap(), previous);
    }
    c.send(resolve(&upgrade, false), Outcome::Cancelled);
    assert!(c.basis().upgrade_id.is_none());
    c.reject(resolve(&upgrade, true));
    let detached = c.upgrade_prompt();
    c.reattach();
    assert!(c.basis().upgrade_id.is_none());
    c.reject(resolve(&detached, true));

    c.leave(CloseChoice::Save);
    assert!(c.view.close.is_some());
    let close = c.basis().upgrade_id.clone().unwrap();
    c.send(resolve(&close, false), Outcome::Cancelled);
    assert!(c.view.close.is_none() && c.view.controls.dirty);
    assert_eq!(c.model(), &graph);
    assert_eq!(fs::read(&path).unwrap(), previous);
    c.leave(CloseChoice::Save);
    let proceed = c.basis().upgrade_id.clone().unwrap();
    c.reject(resolve(&close, true));
    c.ok(resolve(&proceed, true));
    c.finish(Outcome::Accepted);
    assert!(c.view.graph.is_none());
    let saved = json(&path);
    assert_eq!(saved["schemaVersion"], 6);
    assert_eq!(saved["v0"], old["v0"]);
    assert_eq!(saved["documentId"], old["documentId"]);
    assert_eq!(saved["caseId"], old["caseId"]);
    assert_eq!(saved["working"]["generation"], 2);
    assert_eq!(saved["requirements"]["package"]["packageId"], PACKAGE);
    assert_eq!(
        saved["requirements"]["package"]["componentIds"],
        json!([A, B])
    );
    assert_eq!(fs::read(v0).unwrap(), original);
    c.list();
    c.open_entry();
    assert_eq!(c.model(), &graph);
    assert_eq!(c.symbol_x(&feed), 220.);
    assert!(c.view.package.bound.is_none());
    c.reject(resolve(&proceed, true));
    c.quiet_model();
}

#[test]
fn stale_writer_cannot_publish_an_upgrade_or_lose_its_dirty_model() {
    let mut c = fresh();
    let path = c.create_blank("冲突");
    let mut other = Client::library(c.root.clone(), "27.1");
    other.open_entry();
    c.select_basis(&[A]);
    let graph = c.model().clone();
    let id = c.upgrade_prompt();
    other.place(Heater, 20., 50.);
    other.save_managed();
    let winner = fs::read(&path).unwrap();
    c.ok(resolve(&id, true));
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.changed"
    );
    assert!(c.view.controls.dirty && c.basis().upgrade_id.is_none());
    assert_eq!(c.basis().schema_version, 5);
    assert_eq!(c.model(), &graph);
    c.reject(resolve(&id, true));
    assert_eq!(fs::read(path).unwrap(), winner);
}

#[test]
fn undo_to_a_blank_basis_preserves_v6_and_does_not_resurrect_a_binding() {
    let mut c = fresh();
    let path = c.create_blank("无组分");
    c.select_basis(&[]);
    c.upgrade();
    assert_eq!(
        json(&path)["requirements"]["package"]["componentIds"],
        json!([])
    );
    c.back();
    assert!(c.model().property_package_id.is_none() && c.view.package.bound.is_none());
    c.save_managed();
    let unbound = json(&path);
    assert_eq!(unbound["schemaVersion"], 6);
    assert_eq!(unbound["requirements"].get("package"), Some(&Value::Null));
    c.forward();
    assert_eq!(c.model().property_package_id.as_deref(), Some(PACKAGE));
    assert!(c.view.package.bound.is_none());
    c.save_managed();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert_eq!(c.basis().schema_version, 6);
    assert_eq!(c.model().property_package_id.as_deref(), Some(PACKAGE));
    assert!(c.model().components.is_empty() && c.view.package.bound.is_none());
    c.quiet_model();
}

#[test]
fn cold_open_preserves_orphan_and_same_value_review_only_advances_case_generation() {
    let mut c = fresh();
    let path = c.create_blank("换源重开");
    c.select_basis(&[A, B]);
    let (feed, stream) = c.export_feed(20.);
    let replacement = c.place(Source, 370., 15.);
    c.specify(&feed, "25\t75");
    let previous = c.applied_feed(&stream).clone();
    c.commit_edit(TopologyEdit::DeleteUnit { unit_id: feed });
    assert!(c.basis().reviews.is_empty());
    c.upgrade();
    assert_eq!(json(&path)["working"]["reviewStreams"], json!([stream]));
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    c.commit_edit(TopologyEdit::Bind {
        stream_id: stream.clone(),
        source: port(&replacement, "outlet"),
        sink: None,
    });
    assert_eq!(c.applied_feed(&stream), &previous);
    assert!(!c.feed_draft(&replacement).can_edit);
    assert!(c.basis().reviews[0].review_id.is_none());
    c.select_basis(&[B, A]);
    let stale = c.basis().reviews[0].review_id.clone().unwrap();
    c.save_managed();
    let graph = c.model().clone();
    let before = json(&path);
    let root = c.root.clone();
    c.ok(CloseCase);
    drop(c);

    let mut c = Client::library(root, "27.1");
    c.open_entry();
    assert_eq!(c.model(), &graph);
    assert_eq!(c.basis().reviews[0].stream_id, stream);
    assert!(c.basis().reviews[0].review_id.is_none());
    c.select_basis(&[A, B]);
    assert!(!c.view.controls.dirty);
    assert!(c.view.controls.history_id.is_none());
    c.reject(ConfirmFeedReview { review_id: stale });
    let confirm = ConfirmFeedReview {
        review_id: c.basis().reviews[0].review_id.clone().unwrap(),
    };
    c.ok(confirm.clone());
    c.reject(confirm);
    assert_eq!(c.model(), &graph);
    assert!(c.basis().reviews.is_empty());
    assert!(c.view.controls.dirty && !c.layout().dirty);
    assert!(c.view.controls.history_id.is_none());
    c.leave(CloseChoice::Return);
    assert_eq!(json(&path), before);
    c.save_managed();
    let saved = json(&path);
    assert_eq!(saved["working"]["reviewStreams"], json!([]));
    assert_eq!(saved["working"]["sha256"], before["working"]["sha256"]);
    assert_eq!(saved["working"]["generation"], 3);
    assert_eq!(c.model(), &graph);
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert!(c.basis().reviews.is_empty());
    assert_eq!(c.model(), &graph);
    c.quiet_model();
}
