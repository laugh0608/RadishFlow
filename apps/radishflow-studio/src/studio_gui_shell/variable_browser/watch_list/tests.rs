use super::*;
use rf_store::{StoredAuthCacheIndex, StoredCredentialReference, project_v4::FlowPlanSupport};
use rf_ui::{
    InspectorTarget, StreamInspectorDraftField,
    project_query::ProjectFieldValue,
    variable_browser::{VariableField, VariableWatchList},
};
use std::time::UNIX_EPOCH;

fn rows(workspace: &WorkspaceState) -> Vec<WatchRow> {
    let before = workspace.clone();
    let mut view = WatchRows::new(workspace, StudioShellLocale::En);
    assert!(view.rows.is_empty());
    view.get(1);
    view.get(1);
    assert_eq!(view.rows.len(), 1);
    for index in 0..workspace.variable_watch_list.entries().len() {
        view.get(index);
    }
    assert_eq!(
        view.rows.len(),
        workspace.variable_watch_list.entries().len()
    );
    let rows = (0..view.rows.len())
        .map(|index| view.rows.remove(&index).unwrap())
        .collect::<Vec<_>>();
    for row in &rows {
        let Ok(resolved) = &row.value else { continue };
        let selection = &resolved.selection;
        let single = read_selection(workspace, selection, StudioShellLocale::En).unwrap();
        assert_eq!(resolved.read, single);
        let field = ProjectQuery::new(workspace)
            .fields(&selection.object)
            .unwrap()
            .into_iter()
            .find(|d| Some(&d.field) == selection.field.as_ref())
            .unwrap();
        let ProjectFieldValue::Flow(batch) = field.value else {
            panic!("expected flow field")
        };
        assert_eq!(batch, resolved.reference.read(workspace).unwrap());
    }
    assert_eq!(&before, workspace);
    rows
}

#[test]
fn watch_rows_preserve_order_and_qualified_values_across_drafts_and_stale_results() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("watch-projection").unwrap();
    let path = temp.path().join("recycle.rfproj.json");
    std::fs::write(
        &path,
        include_bytes!(
            "../../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json"
        ),
    )
    .unwrap();
    let radishflow_studio::StudioProjectOpen::Editable(mut app) =
        radishflow_studio::read_studio_project_with_support(
            &path,
            FlowPlanSupport::SinglePhaseRecycle,
        )
        .unwrap()
    else {
        panic!("expected editable recycle")
    };
    let ids = app.workspace.prepare_object_identities().unwrap();
    app.workspace.install_saved_object_identities(ids);
    use VariableField::{MolarFlow, Temperature};
    use VariableSection::{Inputs, Results};
    for (stream, section, field) in [
        ("a-out", Inputs, MolarFlow),
        ("product", Results, MolarFlow),
        ("a-out", Inputs, Temperature),
        ("product", Results, Temperature),
    ] {
        let id = VariableId {
            document: app.workspace.document.metadata.document_id.clone(),
            object: ObjectId::Stream(stream.into()),
            section,
            field,
        };
        app.workspace
            .edit_variable_watch_list(&VariableWatchCommand::Add(id))
            .unwrap();
    }
    let mut entries = app.workspace.variable_watch_list.entries().to_vec();
    let old = entries[0]
        .split('/')
        .enumerate()
        .map(|(i, s)| {
            if i == 4 {
                "f68b48c3-618b-4b88-99d5-c558a1305375"
            } else {
                s
            }
        })
        .collect::<Vec<_>>()
        .join("/");
    entries.insert(2, old);
    entries.insert(4, "broken".into());
    app.workspace.variable_watch_list = VariableWatchList::from_saved(Some(entries));
    let missing = rows(&app.workspace);
    assert_eq!(missing[1].value.as_ref().unwrap().read.status, "Missing");
    assert!(missing[2].value.as_ref().err().unwrap().contains("reused"));
    assert_eq!(missing[2].object, "stream:a-out");
    assert!(missing[4].value.as_ref().err().unwrap().contains("format"));
    assert_eq!(missing[3].object, "Feed A");
    assert_eq!(missing[3].field, "Temperature");
    assert_eq!(missing[5].object, "Product");
    let index = StoredAuthCacheIndex::new(
        "https://example.invalid",
        "test",
        StoredCredentialReference::new("test", "test"),
    );
    radishflow_studio::WorkspaceSolveService::new()
        .run_from_auth_cache(&mut app, temp.path(), &index, "unused")
        .unwrap();
    let current = rows(&app.workspace);
    for i in [1, 5] {
        let read = &current[i].value.as_ref().unwrap().read;
        assert_eq!(read.status, "Current");
        assert!(read.copy.is_some() && read.canonical.is_some());
    }
    let stream = rf_types::StreamId::new("a-out");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
    app.update_stream_inspector_draft(&stream, field.clone(), "4 mol/s")
        .unwrap();
    let editing = rows(&app.workspace);
    for i in [0, 1, 3, 5] {
        assert_eq!(
            editing[i].value.as_ref().unwrap().read,
            current[i].value.as_ref().unwrap().read
        );
    }
    app.commit_stream_inspector_draft(&stream, field, UNIX_EPOCH)
        .unwrap()
        .unwrap();
    let stale = rows(&app.workspace);
    assert_eq!(
        stale[0].value.as_ref().unwrap().read.canonical.as_deref(),
        Some("4 mol/s")
    );
    for i in [1, 5] {
        let read = &stale[i].value.as_ref().unwrap().read;
        assert_eq!(read.status, "Stale");
        assert_eq!(read.source, current[i].value.as_ref().unwrap().read.source);
        assert!(read.copy.is_none() && read.canonical.is_none());
    }
}
