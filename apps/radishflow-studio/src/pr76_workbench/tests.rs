use super::*;
use serde_json::json;

#[test]
fn wire_rejects_paths_access_overrides_unknown_actions_and_versions() {
    let mut request =
        json!({"protocolVersion":1,"requestId":"1","action":{"command":"attach_workbench"}});
    let mut w = Workbench::new(PathBuf::new());
    let mut wrong: Request = serde_json::from_value(request.clone()).unwrap();
    wrong.protocol_version = 2;
    assert_eq!(
        w.dispatch(wrong).diagnostic.unwrap().code,
        "studio.workbench.protocol"
    );
    let ok = w.dispatch(serde_json::from_value(request.clone()).unwrap());
    assert_eq!(ok.sequence, 1);
    request["action"] = json!({"command":"update_draft","payload":{"draftId":"3","field":"heaterDuty","text":"1e-"}});
    assert!(serde_json::from_value::<Request>(request.clone()).is_ok());
    for value in [
        json!({"command":"select_package","payload":{"path":"/tmp/not-authorized"}}),
        json!({"command":"confirm_feed_review","payload":{"reviewId":"x","streamId":"spoof"}}),
        json!({"command":"resolve_upgrade","payload":{"upgradeId":"x","confirm":true,"path":"spoof"}}),
        json!({"command":"resolve_upgrade","payload":{"upgradeId":"x"}}),
        json!({"command":"confirm_components","payload":{"candidateId":"a","componentIds":[],"path":"override"}}),
        json!({"command":"discard_package","payload":{"candidateId":"a","editable":true}}),
        json!({"command":"open_sample_copy","path":"project"}),
        json!({"command":"list_cases","payload":{"path":"override"}}),
        json!({"command":"open_case","payload":{"caseId":"C","previewId":"1","path":"override"}}),
        json!({"command":"create_case","payload":{"name":"C","softwareVersion":"fake"}}),
        json!({"command":"preview_fork","payload":{"caseId":"C","previewId":"1","path":"override"}}),
        json!({"command":"fork_case","payload":{"forkId":"1","snapshotId":"a","name":"C","origin":{}}}),
        json!({"command":"fork_case","payload":{"forkId":"1","snapshotId":"a","name":"C","path":"target"}}),
        json!({"command":"fork_case","payload":{"forkId":"1","snapshotId":"a","name":"C","softwareVersion":"fake"}}),
        json!({"command":"close_case","payload":{"discard":true}}),
        json!({"command":"open_saved_copy","path":"project"}),
        json!({"command":"open_saved_copy","payload":{"path":"project"}}),
        json!({"command":"open_saved_copy","payload":{"canOpenSaved":true}}),
        json!({"command":"save_copy","payload":{"saveId":"5","path":"target"}}),
        json!({"command":"save_version","payload":{"saveId":"1","name":"x","note":"","parentSnapshotId":"override"}}),
        json!({"command":"continue_version","payload":{"saveId":"1","snapshotId":"a","choice":"force"}}),
        json!({"command":"continue_version","payload":{"saveId":"1","snapshotId":"a","choice":"keep","path":"/tmp"}}),
        json!({"command":"apply_draft","payload":{"submissionId":"1","intent":"apply","editable":true}}),
        json!({"command":"place_unit","payload":{"placeId":"1","kind":"cooler","x":1,"y":2}}),
        json!({"command":"place_unit","payload":{"placeId":"1","kind":"feed","x":1,"y":2,"unitId":"spoof"}}),
        json!({"command":"place_unit","payload":{"placeId":"1","kind":"feed","x":1,"y":2,"ports":[]}}),
        json!({"command":"move_unit","payload":{"editId":"1","unitId":"u","x":1,"y":2,"path":"spoof"}}),
        json!({"command":"set_viewport","payload":{"editId":"1"}}),
        json!({"command":"set_viewport","payload":{"editId":"1","viewport":[1,2,1]}}),
        json!({"command":"set_viewport","payload":{"editId":"1","viewport":{"x":1,"y":2,"zoom":1,"path":"spoof"}}}),
        json!({"command":"confirm_topology","payload":{"previewId":"1","edit":{}}}),
        json!({"command":"cancel_topology","payload":{"previewId":"1","path":"a"}}),
        json!({"command":"redo","payload":{"historyId":"1"}}),
        json!({"command":"dispatch","payload":"run"}),
    ] {
        request["action"] = value;
        assert!(
            serde_json::from_value::<Request>(request.clone()).is_err(),
            "{request}"
        );
    }
}

#[cfg(unix)]
mod workflow;

#[test]
fn topology_wire_requires_the_whole_target_and_no_client_created_identity() {
    let from = json!({"unitId":"a","port":"outlet"});
    for edit in [
        json!({"kind":"connect","source":from}),
        json!({"kind":"connect","source":from,"sink":null,"streamId":"reserved"}),
        json!({"kind":"connect","source":["a","outlet"],"sink":null}),
        json!({"kind":"connect","source":from,"sink":{"unitId":"b","port":"inlet","force":true}}),
        json!({"kind":"bind","source":from,"sink":null}),
        json!({"kind":"disconnect","streamId":"s","end":"all"}),
        json!({"kind":"delete_unit","unitId":"b","cascade":true}),
        json!({"kind":"delete_stream","streamId":"s","keepPorts":true}),
    ] {
        let action = json!({"command":"preview_topology","payload":{"editId":"1","edit":edit}});
        assert!(
            serde_json::from_value::<Command>(action.clone()).is_err(),
            "{action}"
        );
    }
}
