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
