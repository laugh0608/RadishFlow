//! In-memory models through the normal session, wire and close paths. The
//! underlying on-disk case is still the verified template throughout.
use super::*;
use rf_model::Flowsheet;

fn draft(c: &Client, id: &str) -> DraftView {
    c.view
        .drafts
        .iter()
        .find(|d| d.unit_id == id)
        .unwrap()
        .clone()
}

#[test]
fn blank_and_partial_graphs_cannot_reuse_sample_persistence_or_reviews() {
    let mut c = fresh();
    c.create("空白与半图");
    let path = index(&c.root, &c.library_view().active.as_ref().unwrap().case_id);
    let original = fs::read(&path).unwrap();
    let save_id = c.view.controls.save_id.clone().unwrap();
    let previous = draft(&c, "u-feed");
    let w = &mut c.w.project.as_mut().unwrap().app.workspace;
    let mut unit = w.document.flowsheet.unit(&"u-feed".into()).unwrap().clone();
    w.document.flowsheet = Flowsheet::new("空白");
    w.document.revision += 1;
    c.ok(GetSnapshot);
    assert!(c.view.graph.as_ref().unwrap().units.is_empty());
    assert!(c.view.drafts.is_empty());
    assert!(c.view.controls.save_id.is_none());
    assert!(c.library_view().history.is_none());
    assert_eq!(
        c.reject(SaveCopy {
            save_id: save_id.clone()
        }),
        "studio.workbench.stale"
    );
    unit.ports[0].stream_id = None;
    let w = &mut c.w.project.as_mut().unwrap().app.workspace;
    w.document.flowsheet.insert_unit(unit).unwrap();
    w.document.revision += 1;
    c.ok(GetSnapshot);
    let now = draft(&c, "u-feed");
    assert!(!now.can_edit && now.feed.is_none() && now.diagnostic.is_some());
    assert_eq!(c.view.graph.as_ref().unwrap().units[0].tag, "u-feed");
    assert!(
        !c.reject(DiscardDraft {
            draft_id: previous.draft_id
        })
        .is_empty()
    );
    assert_eq!(
        c.reject(SaveVersion {
            save_id,
            name: String::new(),
            note: String::new()
        }),
        "studio.workbench.stale"
    );
    let r = c.w.request_close().unwrap();
    c.accept(r, Outcome::Accepted);
    let close = c.view.close.as_ref().unwrap();
    assert!(!close.can_save);
    let close_id = close.close_id.clone();
    assert_eq!(
        c.reject(ResolveClose {
            close_id: close_id.clone(),
            choice: CloseChoice::Save
        }),
        "studio.workbench.stale"
    );
    c.send(
        ResolveClose {
            close_id,
            choice: CloseChoice::Return,
        },
        Outcome::Cancelled,
    );
    assert!(c.w.worker.is_none());
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn a_second_feed_is_addressable_without_relabeling_or_overwriting_the_first() {
    let mut c = fresh();
    c.create("双进料");
    let original = draft(&c, "u-feed").feed.unwrap();
    let w = &mut c.w.project.as_mut().unwrap().app.workspace;
    let flow = &mut w.document.flowsheet;
    let mut unit = flow.unit(&"u-feed".into()).unwrap().clone();
    let mut stream = flow.stream(&"s-feed".into()).unwrap().clone();
    unit.id = "feed-b".into();
    stream.id = "stream-b".into();
    unit.ports[0].stream_id = Some(stream.id.clone());
    flow.insert_stream(stream).unwrap();
    flow.insert_unit(unit).unwrap();
    w.document.revision += 1;
    c.ok(GetSnapshot);
    let second = draft(&c, "feed-b");
    assert_eq!(second.feed.as_ref().unwrap().stream_id, "stream-b");
    assert_ne!(second.draft_id, draft(&c, "u-feed").draft_id);
    assert_eq!(serde_json::to_value(&second).unwrap()["unitId"], "feed-b");
    assert!(c.library_view().history.is_none() && c.view.controls.save_id.is_none());
    let edit = |unit: &str| EditFeed {
        unit_id: unit.into(),
        draft_id: second.draft_id.clone(),
        target: FeedTarget::Flow,
        edit: FeedEdit::Replace { text: "12".into() },
    };
    assert!(!c.reject(edit("u-feed")).is_empty());
    assert_eq!(c.view.controls.pending_drafts, 0);
    c.ok(edit("feed-b"));
    let changed = draft(&c, "feed-b");
    assert!(changed.dirty && changed.submission_id.is_some());
    assert_eq!(changed.feed.as_ref().unwrap().flow.text, "12");
    assert_eq!(draft(&c, "u-feed").feed.unwrap(), original);
    assert_eq!(c.view.controls.pending_drafts, 1);
    c.ok(DiscardDraft {
        draft_id: changed.draft_id,
    });
    assert_eq!(c.view.controls.pending_drafts, 0);
    assert_eq!(draft(&c, "feed-b").feed.unwrap().flow, original.flow);
}
